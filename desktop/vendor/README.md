# Patched libraries

i-slint-renderer-software 1.19.1 (GPL-3.0-only, © SixtyFPS GmbH), changed for ryNet in December 2026: the window is drawn
in tiles by several threads (`tiles.rs`), dot patterns are drawn natively (`dots.rs`), and the scene, path and font code
was adapted to them. Everything else is the unmodified registry snapshot.
