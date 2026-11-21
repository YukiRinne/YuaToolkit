# Game tag glossary notice

This directory contains two distinct offline tag datasets:

- `game-tags.zh-CN.json` contains 479 independently curated project entries.
  Its Chinese labels were written for YuaToolkit and take precedence when the
  same normalized tag appears in the imported dictionary.
- `vndb-tags.zh-CN.json` contains 5,438 string entries imported from the Reina
  Manager snapshot at commit
  `f7a4c64375d8218fa331616288abe689b06bfb19`, from
  `src/locales/_VndbTag_zh_CN.json`. Those entries retain the attribution
  supplied by that snapshot to `rui li 2`.

The imported data was verified against the downloaded
`VNDBTranslatorLib_.js` script without executing it. Its header identifies the
original script author as `aotmd`, the license as MIT, and the version as
`5.0.0`. A read-only term-by-term comparison found 5,438 identical terms, zero
missing terms, and zero changed values; the result is retained in
`.preview/reina-dictionary-audit.json`. `rui li 2` is recorded separately as
the attribution on the Reina Manager JSON distribution referenced by the
snapshot.

The project glossary uses the public VNDB and Bangumi tag vocabularies as
terminology references. KoiPage (GPL-3.0-only) and Reina Manager (AGPL-3.0)
were consulted as product and data-source references respectively. No KoiPage
or Reina Manager application/tool source code was copied. Only the MIT-licensed
translation data described above was imported.

The complete MIT declaration is retained in
`VNDBTranslatorLib.LICENSE.txt`. Unknown or untranslated tags are intentionally
passed through unchanged by `translateTag()`.

The notice and license are also copied to `public/third-party-notices` so the
frontend distribution embeds them. The Tauri resource list and portable-release
script include that directory in desktop distributions.
