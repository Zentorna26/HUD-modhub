# Сторонній код

`core/src/ng_key_hashes.in` і `core/src/ng_table_hashes.in` (контрольні суми SHA-1, самих ключів там немає) та алгоритм читання змісту RPF7 взято з [rage-rpf](https://github.com/VIRUXE/rage-rpf), ліцензія MIT.

RAR розпаковує код [UnRAR](https://www.rarlab.com/rar_add.htm) Олександра Рошала через бібліотеку [unrar](https://github.com/muja/unrar.rs) (MIT або Apache-2.0). Умова ліцензії UnRAR: UnRAR source code may be used in any software to handle RAR archives without limitations free of charge, but cannot be used to develop RAR (WinRAR) compatible archiver and to re-create RAR compression algorithm, which is proprietary. Distribution of modified UnRAR source code in separate form or as a part of other software is permitted, provided that full text of this paragraph, starting from "UnRAR source code" words, is included in license, or in documentation if license is not available, and in source code comments of resulting package.

7z розпаковує [sevenz-rust2](https://github.com/hasenbanck/sevenz-rust2), ліцензія Apache-2.0.

Формат `magic.dat` і спосіб його розкодування описано в [CodeWalker](https://github.com/dexyfex/CodeWalker) (dexyfex, Neodymium, Cameron Berry). Сам файл до HUD+ не входить.

Спосіб, у який гра фарбує зброю за палітрою (альфа текстури як номер кольору), і правило лицьового боку граней звірено з шейдерами CodeWalker. Формати BC4, BC5 і BC7 розпаковує [bcdec_rs](https://crates.io/crates/bcdec_rs).
