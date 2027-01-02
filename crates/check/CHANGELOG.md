# Changelog

## [0.3.0](https://github.com/drmartinwimmer/review/compare/code-review-check-v0.2.0...code-review-check-v0.3.0) (2027-01-02)


### ⚠ BREAKING CHANGES

* **check:** minimize public API surface and remove legacy aliases

### Features

* adopt Rust 1.100 features and expand default rust and cargo lint presets ([20a1da2](https://github.com/drmartinwimmer/review/commit/20a1da22692f82ce7c65de03856efffcf9775219))
* adopt Rust 1.100 features and expand default rust and cargo lint presets ([b0dae86](https://github.com/drmartinwimmer/review/commit/b0dae8660d3fbb9bba481c5e4241dd9cec76b528))
* **api:** integrate api-manifest crate for API surface inspection and check ([63b0f8e](https://github.com/drmartinwimmer/review/commit/63b0f8e3d30a8079987e106a4f5047ae5ac754f8))
* **api:** integrate api-manifest crate for API surface inspection and check ([ea06536](https://github.com/drmartinwimmer/review/commit/ea06536713419483f7886c4e2d539f38d99550cc))
* **configure-lints:** add code, error, process, and stack hygiene lints ([1595c8d](https://github.com/drmartinwimmer/review/commit/1595c8d34afc5bd2ad08e84a73a78cbc91d677c9))
* **configure-lints:** add code, error, process, and stack hygiene lints ([c4e3759](https://github.com/drmartinwimmer/review/commit/c4e3759bcab50c89f3c94c6fbbb0825d1a937af8))
* **purist:** add lib_facade_hygiene and no_negative_bool rules, and convert check flags to affirmative ([fc73e66](https://github.com/drmartinwimmer/review/commit/fc73e6698ff0ff444a72e0bb03a734bb4f2f13b9))
* **purist:** add lib_facade_hygiene rule for concise library root files ([9b35fb7](https://github.com/drmartinwimmer/review/commit/9b35fb7d6581be1e5528f37d99b4af39a45ebadc))
* **purist:** add max_nesting_depth rule to enforce code readability ([5b1c11e](https://github.com/drmartinwimmer/review/commit/5b1c11ec0e2db43a5be4762fe96b8b66f9090010))
* **purist:** add max_nesting_depth rule to enforce code readability ([c2e6479](https://github.com/drmartinwimmer/review/commit/c2e647941e5d30b905050a0a1f9b8f0342133a3e))


### Bug Fixes

* **deps:** update TOML parser and purist tests for toml_edit 0.25 and purist 0.8 ([55e2eff](https://github.com/drmartinwimmer/review/commit/55e2eff9b1fe17e192a1e0e7e2e1248f00e869cc))
* **deps:** update TOML parser and purist tests for toml_edit 0.25 and purist 0.8 ([a52f7dd](https://github.com/drmartinwimmer/review/commit/a52f7ddcabaed247f3daa2466ae69784499afca6))


### Code Refactoring

* **check:** minimize public API surface and remove legacy aliases ([ea47c4d](https://github.com/drmartinwimmer/review/commit/ea47c4d8a1065e84237b537311069cb99dcc9337))

## [0.2.0](https://github.com/drmartinwimmer/review/compare/code-review-check-v0.1.0...code-review-check-v0.2.0) (2026-10-06)


### Features

* **check:** reflect purist rename, add markdown/toml/json checks, and use affirmative boolean naming ([11e3dc7](https://github.com/drmartinwimmer/review/commit/11e3dc7fda10be7a7a339d37a9f928f1fc888a3f))
* **m1:** implement core CLI architecture, multi-crate workspace, and cargo-toml lint configurator ([2480005](https://github.com/drmartinwimmer/review/commit/248000576ac3a024bf54fcede570597fabfd62c7))
* Milestone 2 — opinionated linter, 23-rule suite, Cargo target discovery, manifest/in-code config, and command ownership refactor ([391c224](https://github.com/drmartinwimmer/review/commit/391c22425e699286003cdc3ae1b90ba7d2de6062))
* Milestone 3 — linter & formatter runner aggregator (code-review check) ([cf4c469](https://github.com/drmartinwimmer/review/commit/cf4c469f2b6291440f20562ef3b0eb28906759bf))
* **publish:** configure purist crate and release-please workflow ([932d732](https://github.com/drmartinwimmer/review/commit/932d732a32ae6ea94f9a4379de6d9d5dcb52418e))
* **publish:** configure purist crate and release-please workflow ([5574a86](https://github.com/drmartinwimmer/review/commit/5574a86a5e8cd93bae2f6aa46c054aff60d28be2))
* **publish:** configure purist crate and release-please workflow ([b145e7c](https://github.com/drmartinwimmer/review/commit/b145e7cbd27f16a4599ed6b2cb1d67c5e72f1618))
* **publish:** configure purist crate and release-please workflow ([#17](https://github.com/drmartinwimmer/review/issues/17)) ([932d732](https://github.com/drmartinwimmer/review/commit/932d732a32ae6ea94f9a4379de6d9d5dcb52418e))
