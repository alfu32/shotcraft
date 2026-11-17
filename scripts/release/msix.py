#!/usr/bin/env python3
"""Generate and check Store-associated MSIX manifests with a shared identity."""

import argparse
import base64
import hashlib
import json
from pathlib import Path
import re
import subprocess
import xml.etree.ElementTree as ET

from common import ROOT, safe, sha, validate_binary

IDENTITY = ROOT / "packaging/windows/store-identity.json"
NS = {
    "": "http://schemas.microsoft.com/appx/manifest/foundation/windows10",
    "uap": "http://schemas.microsoft.com/appx/manifest/uap/windows10",
    "uap3": "http://schemas.microsoft.com/appx/manifest/uap/windows10/3",
    "uap5": "http://schemas.microsoft.com/appx/manifest/uap/windows10/5",
    "desktop": "http://schemas.microsoft.com/appx/manifest/desktop/windows10",
    "desktop4": "http://schemas.microsoft.com/appx/manifest/desktop/windows10/4",
    "rescap": "http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities",
}
for prefix, namespace in NS.items():
    ET.register_namespace(prefix, namespace)


def identity(path=IDENTITY):
    value = json.loads(path.read_text())
    for field in ("name", "publisher", "publisherDisplayName", "displayName", "packageFamilyName", "storeId"):
        if not isinstance(value.get(field), str) or not value[field].strip():
            raise ValueError("Store identity field missing: " + field)
    if not re.fullmatch(r"[A-Za-z0-9.-]{3,50}", value["name"]):
        raise ValueError("Invalid Store package name")
    if not value["packageFamilyName"].startswith(value["name"] + "_"):
        raise ValueError("Store package family/name mismatch")
    if not isinstance(value.get("versionMajorOffset"), int) or value["versionMajorOffset"] < 0:
        raise ValueError("Invalid MSIX version major offset")
    return value


def package_version(version, config=None):
    config = config or identity()
    if not re.fullmatch(r"(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)", version):
        raise ValueError("MSIX needs a numeric SemVer app version")
    fields = list(map(int, version.split(".")))
    fields[0] += config["versionMajorOffset"]
    if not 1 <= fields[0] <= 65535 or any(value > 65535 for value in fields[1:]):
        raise ValueError("MSIX version exceeds Microsoft Store bounds")
    return ".".join(map(str, fields + [0]))


def manifest(version, arch, config=None):
    if arch not in ("x64", "arm64"):
        raise ValueError("Unsupported MSIX architecture")
    config = config or identity()

    def add(parent, tag, text=None, **attributes):
        prefix, local = tag.split(":", 1) if ":" in tag else ("", tag)
        element = ET.SubElement(parent, "{" + NS[prefix] + "}" + local, attributes)
        element.text = text
        return element

    root = ET.Element("{" + NS[""] + "}Package", IgnorableNamespaces="uap uap5 desktop4 rescap")
    add(root, "Identity", Name=config["name"], Publisher=config["publisher"],
        Version=package_version(version, config), ProcessorArchitecture=arch)
    properties = add(root, "Properties")
    add(properties, "DisplayName", config["displayName"])
    add(properties, "PublisherDisplayName", config["publisherDisplayName"])
    add(properties, "Description", "Take screenshots, then crop, annotate and add notes")
    add(properties, "Logo", "Assets\\StoreLogo.png")
    add(add(root, "Resources"), "Resource", Language="en-us")
    add(add(root, "Dependencies"), "TargetDeviceFamily", Name="Windows.Desktop",
        MinVersion="10.0.17763.0", MaxVersionTested="10.0.22621.0")
    application = add(add(root, "Applications"), "Application", Id="Shotcraft",
                      Executable="shotcraft.exe", EntryPoint="Windows.FullTrustApplication")
    add(application, "uap:VisualElements", DisplayName=config["displayName"],
        Description="Take screenshots, then crop, annotate and add notes", BackgroundColor="transparent",
        Square150x150Logo="Assets\\Square150x150Logo.png", Square44x44Logo="Assets\\Square44x44Logo.png")
    extensions = add(application, "Extensions")
    # Say outright that the command alias starts a windowed app, so Windows never gives it a console.
    alias = add(extensions, "uap5:Extension", Category="windows.appExecutionAlias",
                Executable="shotcraft.exe", EntryPoint="Windows.FullTrustApplication")
    alias_element = add(alias, "uap5:AppExecutionAlias")
    alias_element.set("{" + NS["desktop4"] + "}Subsystem", "windows")
    add(alias_element, "uap5:ExecutionAlias", Alias="shotcraft.exe")
    add(add(root, "Capabilities"), "rescap:Capability", Name="runFullTrust")
    return ET.tostring(root, encoding="utf-8", xml_declaration=True)


def check_manifest(data, version, arch):
    expected = ET.fromstring(manifest(version, arch))
    actual = ET.fromstring(data)

    def structure(element):
        return (element.tag, element.attrib, (element.text or "").strip(),
                [structure(child) for child in element])

    if structure(actual) != structure(expected):
        raise ValueError("MSIX manifest differs from the configured Store identity/version")


def check_block_map(archive):
    """Independently check every payload block against the signed MSIX block map."""
    block_map = ET.fromstring(archive.read("AppxBlockMap.xml"))
    namespace = "{http://schemas.microsoft.com/appx/2010/blockmap}"
    if block_map.tag != namespace + "BlockMap" or block_map.get("HashMethod") != "http://www.w3.org/2001/04/xmlenc#sha256":
        raise ValueError("Unsupported MSIX block map")
    seen = set()
    for entry in block_map:
        name = entry.get("Name", "").replace("\\", "/")
        safe(name)
        if name in seen:
            raise ValueError("Duplicate MSIX block-map entry")
        seen.add(name)
        data = archive.read(name)
        if len(data) != int(entry.get("Size", "-1")):
            raise ValueError("MSIX block-map size mismatch: " + name)
        blocks = entry.findall(namespace + "Block")
        file_hashes = entry.findall("{http://schemas.microsoft.com/appx/2021/blockmap}FileHash")
        if len(file_hashes) > 1 or len(entry) != len(blocks) + len(file_hashes):
            raise ValueError("Unsupported MSIX block-map file entry: " + name)
        for file_hash in file_hashes:
            digest = base64.b64encode(hashlib.sha256(data).digest()).decode()
            if file_hash.get("Hash") != digest:
                raise ValueError("MSIX block-map whole-file digest mismatch: " + name)
        if len(blocks) != (len(data) + 65535) // 65536:
            raise ValueError("MSIX block-map block count mismatch: " + name)
        for offset, block in enumerate(blocks):
            digest = base64.b64encode(hashlib.sha256(data[offset * 65536:(offset + 1) * 65536]).digest()).decode()
            if block.tag != namespace + "Block" or block.get("Hash") != digest:
                raise ValueError("MSIX block-map digest mismatch: " + name)
    excluded = {"AppxBlockMap.xml", "AppxSignature.p7x", "[Content_Types].xml"}
    if "AppxMetadata/CodeIntegrity.cat" not in seen:
        excluded.add("AppxMetadata/CodeIntegrity.cat")
    if seen != {item.filename for item in archive.infolist() if not item.is_dir()} - excluded:
        raise ValueError("MSIX block-map inventory mismatch")


def check_certificate(data):
    result = subprocess.run(["openssl", "x509", "-inform", "DER", "-subject", "-nameopt", "RFC2253", "-noout"],
                            input=data, capture_output=True)
    if result.returncode or result.stdout.decode().strip() != "subject=" + identity()["publisher"]:
        raise ValueError("MSIX public certificate does not match Store publisher")


def check_package(archive, version, arch, portable_manifest=None):
    if len(archive.namelist()) != len(set(archive.namelist())):
        raise ValueError("Duplicate MSIX ZIP entry")
    check_manifest(archive.read("AppxManifest.xml"), version, arch)
    signature = archive.read("AppxSignature.p7x")
    if not signature.startswith(b"PKCX") or len(signature) < 64:
        raise ValueError("MSIX signature missing or invalid")
    check_block_map(archive)
    if portable_manifest is not None:
        if json.loads(archive.read("package-manifest.json")) != portable_manifest:
            raise ValueError("MSIX payload differs from its portable source")
        for name, entry in portable_manifest["files"].items():
            safe(name)
            value = archive.read(name)
            if len(value) != entry["size"] or sha(value) != entry["sha256"]:
                raise ValueError("MSIX payload digest mismatch: " + name)
        validate_binary(portable_manifest["target"], archive.read("shotcraft.exe"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", required=True)
    parser.add_argument("--arch", choices=("x64", "arm64"), required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.write_bytes(manifest(args.version, args.arch))
