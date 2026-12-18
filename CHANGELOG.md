# Changelog

## [0.7.0](https://github.com/gippo-ai/scrigno/compare/v0.6.1...v0.7.0) (2026-12-18)

### Features

* SSH agent and command line on Windows ([#10](https://github.com/gippo-ai/scrigno/issues/10)) ([7238933](https://github.com/gippo-ai/scrigno/commit/7238933b0578ed2cb766f1961c8a20a9637c0eed))

## [0.6.1](https://github.com/gippo-ai/scrigno/compare/v0.6.0...v0.6.1) (2026-12-18)

### Bug Fixes

* **ssh:** refuse an encrypted key that asks for too many key-stretching rounds ([e71c5ac](https://github.com/gippo-ai/scrigno/commit/e71c5ac3688a80f7b3892c72678163662d74adf6))

## [0.6.0](https://github.com/gippo-ai/scrigno/compare/v0.5.0...v0.6.0) (2026-12-17)

### Features

* update Scrigno from the app, from signed GitHub releases ([bdf104b](https://github.com/gippo-ai/scrigno/commit/bdf104b30b8f026d799ed4a52c4119084b3cbb91))

### Bug Fixes

* **update:** replace the program on Windows by renaming, keep test fixtures byte-exact ([7d1882f](https://github.com/gippo-ai/scrigno/commit/7d1882fe7d884aeb0d445fdc7edfe543de629480))

## [0.5.0](https://github.com/gippo-ai/scrigno/compare/v0.4.0...v0.5.0) (2026-12-17)

### Features

* redesign the interface and stop writing the Secret Key in plaintext ([b685c92](https://github.com/gippo-ai/scrigno/commit/b685c921041e46570cc5d64055741ba03df03fc7))

### Bug Fixes

* **crypto:** bound untrusted KDF and nonce fields before using them ([08a9e16](https://github.com/gippo-ai/scrigno/commit/08a9e16ee1c13eb7379e125a371a7355d9388325))
* **deps:** update the SSH signing stack and wipe AES-GCM state ([24e066a](https://github.com/gippo-ai/scrigno/commit/24e066a59b9914496b138cdec2bc8f4185a12180))
* **release:** ship third-party licence notices and an SBOM ([f2ca481](https://github.com/gippo-ai/scrigno/commit/f2ca4814de5a31c08b9fef5a39537b37846a7b33))

## [0.4.0](https://github.com/gippo-ai/scrigno/compare/v0.3.0...v0.4.0) (2026-12-16)

### Features

* open source under GPL-3.0-or-later ([43720c1](https://github.com/gippo-ai/scrigno/commit/43720c1dc43499a5362c2ade574aaafb5276a9e8))

### Bug Fixes

* **ui:** sharp rendering on 1x screens, and dialogs above the dimmed page ([cca721f](https://github.com/gippo-ai/scrigno/commit/cca721f028cf69b64b9248e77905f26db65d2f6d))

Scrigno was developed privately up to 0.3.0, which is the first public version: this log starts there.
