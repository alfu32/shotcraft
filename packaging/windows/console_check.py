#!/usr/bin/env python3
"""Report whether a running Windows process has a console, and which windows it shows.

Usage: console_check.py PID REPORT.json
Exits with 1 when the process has a console, 2 when it has stopped, otherwise 0.
"""

import ctypes
import json
import sys
from ctypes import wintypes

STILL_ACTIVE = 259
PROCESS_QUERY_LIMITED_INFORMATION = 0x1000


def main():
    pid = int(sys.argv[1])
    report_path = sys.argv[2]
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    user32 = ctypes.WinDLL("user32", use_last_error=True)
    kernel32.OpenProcess.restype = wintypes.HANDLE
    kernel32.GetConsoleWindow.restype = wintypes.HWND

    handle = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
    code = wintypes.DWORD()
    running = bool(handle) and bool(kernel32.GetExitCodeProcess(handle, ctypes.byref(code)))
    running = running and code.value == STILL_ACTIVE
    if handle:
        kernel32.CloseHandle(handle)

    windows = []
    visit_type = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

    def visit(hwnd, _):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid and user32.IsWindowVisible(hwnd):
            name = ctypes.create_unicode_buffer(256)
            user32.GetClassNameW(hwnd, name, 256)
            windows.append(name.value)
        return True

    user32.EnumWindows(visit_type(visit), 0)

    # A process has a console exactly when another process can attach to it.
    # Nothing is printed from here on, because this probe leaves its own console.
    kernel32.FreeConsole()
    console = bool(kernel32.AttachConsole(pid))
    console_visible = False
    if console:
        console_window = kernel32.GetConsoleWindow()
        console_visible = bool(console_window) and bool(user32.IsWindowVisible(console_window))
        kernel32.FreeConsole()

    report = dict(pid=pid, running=running, console=console,
                  console_visible=console_visible, windows=windows)
    with open(report_path, "w", encoding="utf-8") as file:
        json.dump(report, file)
    if not running:
        return 2
    return 1 if console else 0


if __name__ == "__main__":
    sys.exit(main())
