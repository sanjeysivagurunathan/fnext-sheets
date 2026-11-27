# OOXML boundary

The Rust engine is deliberately file-format agnostic. This package owns the future ECMA-376 reader/writer and its round-trip preservation model.

The non-negotiable rule for this package is that an unsupported OOXML part is retained byte-for-byte when a workbook is opened and saved. No implementation should replace an unknown part with an approximation or silently discard it.

Initial milestones:

1. ZIP package manifest and relationship reader
2. Streaming `sharedStrings`, worksheet cell and style readers
3. Preserve-through writer for unknown parts and extension lists
4. Golden round-trip corpus tests before exposing `.xlsx` editing in the desktop UI
