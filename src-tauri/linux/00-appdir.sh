# Export APPDIR before the other AppRun hooks run. The GStreamer hook references
# APPDIR, and the GTK hook only sets it later in the startup sequence.
export APPDIR="${APPDIR:-$(dirname "$(realpath "$0")")}"
