"""What the stress test measures, for every picture tier."""

TIERS = ("small", "medium", "high", "heavy")

# Reported by `shotcraft --benchmark TIER`.
PICTURE_OPERATIONS = {
    "redraw": "Redraw the whole picture after a change",
    "live_stroke": "Show one more stroke while drawing it",
    "flatten": "Build the finished picture for saving or copying",
    "encode_png": "Turn the finished picture into a PNG file",
}

OPERATIONS = dict(
    PICTURE_OPERATIONS,
    open_window="Start the app and deliver its first window picture",
)
