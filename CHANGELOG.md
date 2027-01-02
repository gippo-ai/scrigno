# Changelog

## [0.23.0](https://github.com/gippo-ai/scrigno/compare/v0.22.1...v0.23.0) (2027-01-02)

### Features

* **import:** read KeePass and KeePassXC databases ([db0a387](https://github.com/gippo-ai/scrigno/commit/db0a38740460abc3626b7427dec919110ccc57ef))

## [0.22.1](https://github.com/gippo-ai/scrigno/compare/v0.22.0...v0.22.1) (2027-01-02)

### Bug Fixes

* **deps:** update zbus for RUSTSEC-2026-0752 ([ea03e7b](https://github.com/gippo-ai/scrigno/commit/ea03e7b35a26f455ce3e697ebba7d5111f725673))
* **totp:** stop the QR reader from searching outside a picture ([d9f4df8](https://github.com/gippo-ai/scrigno/commit/d9f4df898f59d4c89b2c35f0bb17a6e19a51d214))

## [0.22.0](https://github.com/gippo-ai/scrigno/compare/v0.21.0...v0.22.0) (2026-12-30)

### Features

* **browser:** fill in cards and identities ([4732976](https://github.com/gippo-ai/scrigno/commit/4732976d85cf826694e6296b0eb1e9f7e4d68c2e))

### Bug Fixes

* **deps:** update zbus and zvariant for two advisories ([e5a24e2](https://github.com/gippo-ai/scrigno/commit/e5a24e2b341a4026a31fcc50bd40c7049663b22f))

## [0.21.0](https://github.com/gippo-ai/scrigno/compare/v0.20.0...v0.21.0) (2026-12-29)

### Features

* **ui:** search the vault from any program ([912f27c](https://github.com/gippo-ai/scrigno/commit/912f27cc6eaf463f511823d1938ac9f32928f5a0))

## [0.20.0](https://github.com/gippo-ai/scrigno/compare/v0.19.0...v0.20.0) (2026-12-29)

### Features

* **vault:** attach files to an item ([0d2d920](https://github.com/gippo-ai/scrigno/commit/0d2d920fe9a9666577b2cb04facb2bc9d772c0e2))

### Bug Fixes

* **import:** do not wait for ever on a named pipe ([27aea66](https://github.com/gippo-ai/scrigno/commit/27aea66aee2e83fbe951f7ed8add694458473c07))
* **vault:** give an attached file the same name each time ([81252fe](https://github.com/gippo-ai/scrigno/commit/81252feda564d12a989560c7940327f7fbfa0b64))

## [0.19.0](https://github.com/gippo-ai/scrigno/compare/v0.18.0...v0.19.0) (2026-12-28)

### Features

* **browser:** make a password for the page that asks for one ([277601d](https://github.com/gippo-ai/scrigno/commit/277601d74a1bafefcbb9d5c234445d2196c6ab9d))
* **totp:** read a one-time code from a picture of its QR code ([33b3f85](https://github.com/gippo-ai/scrigno/commit/33b3f85fd73c8bb385e0bca9699212e6a294c4de))

## [0.18.0](https://github.com/gippo-ai/scrigno/compare/v0.17.1...v0.18.0) (2026-12-28)

### Features

* **export:** export everything, passkeys included ([1c813ff](https://github.com/gippo-ai/scrigno/commit/1c813fffa8b7c1e77e54b03e94314d89d0b4477b))

## [0.17.1](https://github.com/gippo-ai/scrigno/compare/v0.17.0...v0.17.1) (2026-12-28)

### Bug Fixes

* **deps:** update zbus, ssh-key, base64 and libc ([90ab5ba](https://github.com/gippo-ai/scrigno/commit/90ab5bae45e24d32046e28d779d4c16e1e9ad652))

## [0.17.0](https://github.com/gippo-ai/scrigno/compare/v0.16.0...v0.17.0) (2026-12-28)

### Features

* **browser:** save a login typed in a page ([47521b5](https://github.com/gippo-ai/scrigno/commit/47521b5eca65c04272b5a6d88efd0982e45f1740))

## [0.16.0](https://github.com/gippo-ai/scrigno/compare/v0.15.0...v0.16.0) (2026-12-27)

### Features

* import passkeys from a Bitwarden export ([9cc9e09](https://github.com/gippo-ai/scrigno/commit/9cc9e096c9944425a36d51826b9d7673ffcdc0d5))
* **ssh:** limit a key to the servers it is for ([1fb02d8](https://github.com/gippo-ai/scrigno/commit/1fb02d800b510df67d3bdacab0bbfc75949e77b2))
* **vault:** merge two copies of the vault that were both changed ([148b747](https://github.com/gippo-ai/scrigno/commit/148b7472158e2dd78021148aea23491240c83ed2))

### Bug Fixes

* **peer:** recognise programs without a code signature on Intel Macs ([780c0ad](https://github.com/gippo-ai/scrigno/commit/780c0ad9f2cdcdc0c1d784f0543a522d0a8c9f3b))
* **ssh:** ask every time about a program without a code signature on macOS ([2459805](https://github.com/gippo-ai/scrigno/commit/245980507312d933f81ab48ac07464dad82da4c1))
* **ssh:** on a forwarded connection, believe only a server named in the signed data ([2ae9acd](https://github.com/gippo-ai/scrigno/commit/2ae9acd7031154c821e29586dead1e3e462c7486))
* **ssh:** on macOS, identify a program only while it runs what is in its file ([86d8d42](https://github.com/gippo-ai/scrigno/commit/86d8d425b9c971ebca9f6e74236d25ff1461713a))

## [0.15.0](https://github.com/gippo-ai/scrigno/compare/v0.14.1...v0.15.0) (2026-12-27)

### Features

* create and use passkeys in the browser, on request ([ecb7080](https://github.com/gippo-ai/scrigno/commit/ecb7080f5acb1742749cb61f69b46af3bd73a337))

## [0.14.1](https://github.com/gippo-ai/scrigno/compare/v0.14.0...v0.14.1) (2026-12-27)

### Bug Fixes

* say when the vault was written by a newer version ([f07f630](https://github.com/gippo-ai/scrigno/commit/f07f63048f0f92834639a844006cb7603cdddd7b))

## [0.14.0](https://github.com/gippo-ai/scrigno/compare/v0.13.0...v0.14.0) (2026-12-27)

### Features

* release for Linux on 64-bit ARM ([f91cde2](https://github.com/gippo-ai/scrigno/commit/f91cde25c5d63bb0953dbd761bf2bfcbac0d0da4))

## [0.13.0](https://github.com/gippo-ai/scrigno/compare/v0.12.1...v0.13.0) (2026-12-27)

### Features

* import from 1Password and Bitwarden ([c22f1c4](https://github.com/gippo-ai/scrigno/commit/c22f1c4190f42efa0e11a1906a3cf4103bb21956)), references [PKCS#8](https://github.com/PKCS/issues/8)

## [0.12.1](https://github.com/gippo-ai/scrigno/compare/v0.12.0...v0.12.1) (2026-12-27)

### Bug Fixes

* close scrigno mcp again after a request that failed on Linux ([779e7fe](https://github.com/gippo-ai/scrigno/commit/779e7fea2f7066db84e48117a188334f620e35a3))

## [0.12.0](https://github.com/gippo-ai/scrigno/compare/v0.11.0...v0.12.0) (2026-12-26)

### Features

* fill in logins in the browser, on request ([f107b55](https://github.com/gippo-ai/scrigno/commit/f107b557dfb962d35bc2ae497bbeaa76b0fda39b))

### Bug Fixes

* recognise the scrigno command on Linux ([c1c5b20](https://github.com/gippo-ai/scrigno/commit/c1c5b208e2063d774afd6eefe33c543fc8e028ab))

## [0.11.0](https://github.com/gippo-ai/scrigno/compare/v0.10.1...v0.11.0) (2026-12-25)

### Features

* hold ECDSA and post-quantum SSH keys ([7e3578b](https://github.com/gippo-ai/scrigno/commit/7e3578b2490d254d36c49c01de770215a081be27))

## [0.10.1](https://github.com/gippo-ai/scrigno/compare/v0.10.0...v0.10.1) (2026-12-25)

### Bug Fixes

* lock the vault when the screen is locked while it is being opened ([26d0c33](https://github.com/gippo-ai/scrigno/commit/26d0c3353a394f4cadf5929215754f3ffaa3e65a))

## [0.10.0](https://github.com/gippo-ai/scrigno/compare/v0.9.4...v0.10.0) (2026-12-25)

### Features

* lock with the screen and close the process and window on Windows ([b3e010a](https://github.com/gippo-ai/scrigno/commit/b3e010af0e46b42b568c4aeae6c3583e73079979))

## [0.9.4](https://github.com/gippo-ai/scrigno/compare/v0.9.3...v0.9.4) (2026-12-25)

### Bug Fixes

* **deps:** update eframe to 0.38, toml to 1 and the compiler to Rust 1.100 ([798ce25](https://github.com/gippo-ai/scrigno/commit/798ce2536ea63290b404fbe2ba1b5ecb022e386f))

## [0.9.3](https://github.com/gippo-ai/scrigno/compare/v0.9.2...v0.9.3) (2026-12-25)

### Bug Fixes

* **deps:** bump dirs from 6.0.0 to 7.0.0 ([ab99fa6](https://github.com/gippo-ai/scrigno/commit/ab99fa60b75e3ae38c2ad6dc9b55a256daad792b))
* **deps:** bump the rust-crates group across 1 directory with 6 updates ([69c7e61](https://github.com/gippo-ai/scrigno/commit/69c7e614f3bdd4d6d6d75e401ca78eb7d2eb20c4))

## [0.9.2](https://github.com/gippo-ai/scrigno/compare/v0.9.1...v0.9.2) (2026-12-25)

### Bug Fixes

* **deps:** move the vault cryptography to the current RustCrypto generation ([3731b8d](https://github.com/gippo-ai/scrigno/commit/3731b8dfc84e9ffcd95adbe7f82beb848716f391))

## [0.9.1](https://github.com/gippo-ai/scrigno/compare/v0.9.0...v0.9.1) (2026-12-25)

### Bug Fixes

* **ssh:** verify ECDSA and certificate host keys, and always ask when a server cannot be verified ([aefa8ed](https://github.com/gippo-ai/scrigno/commit/aefa8edd4f412dd0178b01eecd309f6d63fa7134))

## [0.9.0](https://github.com/gippo-ai/scrigno/compare/v0.8.4...v0.9.0) (2026-12-19)

### Features

* **ui:** redesign the window with frosted surfaces, ringed wells and one violet action ([365415e](https://github.com/gippo-ai/scrigno/commit/365415e9815570bd86db09328375b6fd868c613f))

## [0.8.4](https://github.com/gippo-ai/scrigno/compare/v0.8.3...v0.8.4) (2026-12-19)

### Bug Fixes

* **cli:** drop an approval prompt from the window when its time runs out ([f470c94](https://github.com/gippo-ai/scrigno/commit/f470c94ad2a9290b1f0ed86c8608b323453bcb94))
* **ui:** let an armed approval prompt be clicked, and re-arm it after the window was covered ([53afeab](https://github.com/gippo-ai/scrigno/commit/53afeaba51054cce9cce2aabe05d2524cc60d019))

## [0.8.3](https://github.com/gippo-ai/scrigno/compare/v0.8.2...v0.8.3) (2026-12-19)

### Bug Fixes

* **cli:** count a request whose caller hung up as a refusal ([9e13349](https://github.com/gippo-ai/scrigno/commit/9e13349bc1a0fd0b7074c213c4f06b6f84766dd7))

## [0.8.2](https://github.com/gippo-ai/scrigno/compare/v0.8.1...v0.8.2) (2026-12-19)

### Bug Fixes

* **cli:** withdraw abandoned requests and arm each approval prompt on its own ([6245e17](https://github.com/gippo-ai/scrigno/commit/6245e17e9fd04c74e61e35e1baf948547da656bb))

## [0.8.1](https://github.com/gippo-ai/scrigno/compare/v0.8.0...v0.8.1) (2026-12-19)

### Bug Fixes

* **cli:** separate the variables from the command in what the person approves ([1be078b](https://github.com/gippo-ai/scrigno/commit/1be078b5c504735f1916748f9effe17120dab04f))

## [0.8.0](https://github.com/gippo-ai/scrigno/compare/v0.7.0...v0.8.0) (2026-12-19)

### Features

* **cli:** MCP server so AI agents can use secrets without seeing them ([a0a4247](https://github.com/gippo-ai/scrigno/commit/a0a424762445650e03530a3b1370a69f7de06fa3))

### Bug Fixes

* **cli:** never cut a command shown for approval, and show it unambiguously ([ab1adda](https://github.com/gippo-ai/scrigno/commit/ab1adda83f78f3ea5e95bb983c676ed22f0dd8f2))
* **ipc:** keep the pipe name held when a Windows client leaves before the accept ([df6e3cc](https://github.com/gippo-ai/scrigno/commit/df6e3cceb9e57b160020977662b7cb3365e84b4e))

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
