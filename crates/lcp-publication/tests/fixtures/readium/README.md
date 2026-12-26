# Readium schemas

The files under this folder, this one apart, are copied verbatim from two Readium repositories, each under its BSD 3-Clause licence, whose notices are below. The tests validate our LCP for PDF manifest against them.

- <https://github.com/readium/lcp-specs> at commit `812dd91d6b90087e657a5c94d04e6f16abd8873b`
- <https://github.com/readium/webpub-manifest> at commit `3e814eca50734d25a54034e909e561ac91855c8c`

| File | Repository | Source file |
|---|---|---|
| `lcp-specs/lcpdf.schema.json` | `lcp-specs` | `schema/lcpdf.schema.json` |
| `webpub-manifest/a11y.schema.json` | `webpub-manifest` | `schema/a11y.schema.json` |
| `webpub-manifest/altIdentifier.schema.json` | `webpub-manifest` | `schema/altIdentifier.schema.json` |
| `webpub-manifest/article.schema.json` | `webpub-manifest` | `schema/article.schema.json` |
| `webpub-manifest/chapter.schema.json` | `webpub-manifest` | `schema/chapter.schema.json` |
| `webpub-manifest/collection.schema.json` | `webpub-manifest` | `schema/collection.schema.json` |
| `webpub-manifest/contributor.schema.json` | `webpub-manifest` | `schema/contributor.schema.json` |
| `webpub-manifest/episode.schema.json` | `webpub-manifest` | `schema/episode.schema.json` |
| `webpub-manifest/extensions/encryption/properties.schema.json` | `webpub-manifest` | `schema/extensions/encryption/properties.schema.json` |
| `webpub-manifest/extensions/epub/metadata.schema.json` | `webpub-manifest` | `schema/extensions/epub/metadata.schema.json` |
| `webpub-manifest/extensions/epub/properties.schema.json` | `webpub-manifest` | `schema/extensions/epub/properties.schema.json` |
| `webpub-manifest/extensions/epub/subcollections.schema.json` | `webpub-manifest` | `schema/extensions/epub/subcollections.schema.json` |
| `webpub-manifest/issue.schema.json` | `webpub-manifest` | `schema/issue.schema.json` |
| `webpub-manifest/language-map.schema.json` | `webpub-manifest` | `schema/language-map.schema.json` |
| `webpub-manifest/link.schema.json` | `webpub-manifest` | `schema/link.schema.json` |
| `webpub-manifest/metadata.schema.json` | `webpub-manifest` | `schema/metadata.schema.json` |
| `webpub-manifest/periodical.schema.json` | `webpub-manifest` | `schema/periodical.schema.json` |
| `webpub-manifest/publication.schema.json` | `webpub-manifest` | `schema/publication.schema.json` |
| `webpub-manifest/season.schema.json` | `webpub-manifest` | `schema/season.schema.json` |
| `webpub-manifest/series.schema.json` | `webpub-manifest` | `schema/series.schema.json` |
| `webpub-manifest/storyArc.schema.json` | `webpub-manifest` | `schema/storyArc.schema.json` |
| `webpub-manifest/subcollection.schema.json` | `webpub-manifest` | `schema/subcollection.schema.json` |
| `webpub-manifest/subject.schema.json` | `webpub-manifest` | `schema/subject.schema.json` |
| `webpub-manifest/volume.schema.json` | `webpub-manifest` | `schema/volume.schema.json` |

`webpub-manifest/link.schema.json` refers to `https://specs.opds.io/schema/properties.schema.json`, which is not copied: the validator runs offline, and an LCP for PDF manifest has no OPDS link property. [`../hand/opds-properties.schema.json`](../hand/opds-properties.schema.json), written by us, accepts any object in its place.

## Licence of `lcp-specs`

```text
BSD 3-Clause License

Copyright (c) 2017, Readium
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

* Redistributions of source code must retain the above copyright notice, this
  list of conditions and the following disclaimer.

* Redistributions in binary form must reproduce the above copyright notice,
  this list of conditions and the following disclaimer in the documentation
  and/or other materials provided with the distribution.

* Neither the name of the copyright holder nor the names of its
  contributors may be used to endorse or promote products derived from
  this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## Licence of `webpub-manifest`

```text
BSD 3-Clause License

Copyright (c) 2017, Readium Foundation
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

* Redistributions of source code must retain the above copyright notice, this
  list of conditions and the following disclaimer.

* Redistributions in binary form must reproduce the above copyright notice,
  this list of conditions and the following disclaimer in the documentation
  and/or other materials provided with the distribution.

* Neither the name of the copyright holder nor the names of its
  contributors may be used to endorse or promote products derived from
  this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
