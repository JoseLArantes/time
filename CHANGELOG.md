# Changelog

## [1.1.0](https://github.com/JoseLArantes/time/compare/v1.0.0...v1.1.0) (2026-12-17)


### Features

* **desktop:** unify Windows and Linux Control Plane in Rust/Slint app ([fb6b877](https://github.com/JoseLArantes/time/commit/fb6b87738e143db8cabaaba417ba573567427430))
* **macos:** add Day timeline section with smart focus chunks and hourly view ([3191b7b](https://github.com/JoseLArantes/time/commit/3191b7bb2aacd72e4a46e18adf6a673d3dc972be))


### Bug Fixes

* **desktop:** enable Slint backend-default, install Linux deps in CI, and fix clippy warnings ([0adb48c](https://github.com/JoseLArantes/time/commit/0adb48cb2e51bd3fd5b951602986cdce3619fbd2))
* **desktop:** resolve clippy warnings in paths ([876f19b](https://github.com/JoseLArantes/time/commit/876f19b2f80002fd221f0f570366170d095047ae))

## [1.0.0](https://github.com/JoseLArantes/time/compare/v1.0.0...v1.0.0) (2026-12-16)


### Features

* **daemon:** add manual timer endpoints and newest-first timeline ordering ([0949aa2](https://github.com/JoseLArantes/time/commit/0949aa27475144810cd17a176c3cfbc7e03ebc85))
* **daemon:** implement macOS Rust time tracker MVP and local REST API ([1454238](https://github.com/JoseLArantes/time/commit/1454238dcb4602b8dcab81ea10ac467de3b25e53))
* **docs:** add GitHub Pages landing page, README badges, and release metadata ([ff4c882](https://github.com/JoseLArantes/time/commit/ff4c8825941b0aa27f9fdc21066e378878e80fae))
* **docs:** integrate macOS screenshots on landing page, add demo script, and simplify status label ([cbd747e](https://github.com/JoseLArantes/time/commit/cbd747e2e7df2b5513e734cce7ce2d1b6213f5c0))
* **docs:** update landing page fonts, add GitHub links, and configure Pages deploy ([5183da9](https://github.com/JoseLArantes/time/commit/5183da9affe9bee25464a46a875f86c9a095390c))
* **macos:** add native SwiftUI menu bar app and bundle script ([76d2b80](https://github.com/JoseLArantes/time/commit/76d2b80ea3a98921f4fd8619e5ac2377adfddefb))
* **macos:** add reports & invoice export, responsive overview panels, and SVG logos ([4969d85](https://github.com/JoseLArantes/time/commit/4969d8561c139361bf64542a99cd2472ce77941f))
* **macos:** add Toggl-style timer, responsive layout, auto-start daemon, and updated logos ([4f15e78](https://github.com/JoseLArantes/time/commit/4f15e7810e9ace86ce59fe64d9211c9203142037))
* **macos:** remove sample data, update transparent icons, and fix Accessibility detection ([73e096f](https://github.com/JoseLArantes/time/commit/73e096f544d26ac15eac1d94ed34998594a5cd85))
* prepare multi-platform structure, user-first README, and dynamic Pulse colors ([e53041c](https://github.com/JoseLArantes/time/commit/e53041cac1010a001789d63b985bbe1fd884df72))
* **storage:** seed macOS app catalog via compact TSV and optimize release size ([36dc4ac](https://github.com/JoseLArantes/time/commit/36dc4ac0b022d1c969598b197d22eee23e1942d7))
* **windows:** implement Windows collector, tray app, autostart, and packaging ([1a9f751](https://github.com/JoseLArantes/time/commit/1a9f7513e320fea9ad538b30c8af8c6326515956))


### Bug Fixes

* ci failures ([301b166](https://github.com/JoseLArantes/time/commit/301b166729ec093fdcc5ea64cf36305e0ecf0c4a))
* ci failures ([6e4a7d1](https://github.com/JoseLArantes/time/commit/6e4a7d1211ecaef7e0a90f5d44e4f80c86e89c65))
* ci failures ([59c3d62](https://github.com/JoseLArantes/time/commit/59c3d6234dfd3d0b527f6a70499a24821c64c302))
* **collector:** use CoreGraphics window list for live frontmost app detection ([d178344](https://github.com/JoseLArantes/time/commit/d178344c88a6f0e7da490e87d96c98b8d519e07c))
* **release:** use time package name and pass GH_REPO in CI upload ([fedb4c3](https://github.com/JoseLArantes/time/commit/fedb4c3bfebaa17c7fda74436b085605f8afb5f1))

## 1.0.0 (2026-12-15)


### Features

* **daemon:** add manual timer endpoints and newest-first timeline ordering ([0949aa2](https://github.com/JoseLArantes/time/commit/0949aa27475144810cd17a176c3cfbc7e03ebc85))
* **daemon:** implement macOS Rust time tracker MVP and local REST API ([1454238](https://github.com/JoseLArantes/time/commit/1454238dcb4602b8dcab81ea10ac467de3b25e53))
* **docs:** add GitHub Pages landing page, README badges, and release metadata ([ff4c882](https://github.com/JoseLArantes/time/commit/ff4c8825941b0aa27f9fdc21066e378878e80fae))
* **docs:** integrate macOS screenshots on landing page, add demo script, and simplify status label ([cbd747e](https://github.com/JoseLArantes/time/commit/cbd747e2e7df2b5513e734cce7ce2d1b6213f5c0))
* **docs:** update landing page fonts, add GitHub links, and configure Pages deploy ([5183da9](https://github.com/JoseLArantes/time/commit/5183da9affe9bee25464a46a875f86c9a095390c))
* **macos:** add native SwiftUI menu bar app and bundle script ([76d2b80](https://github.com/JoseLArantes/time/commit/76d2b80ea3a98921f4fd8619e5ac2377adfddefb))
* **macos:** add reports & invoice export, responsive overview panels, and SVG logos ([4969d85](https://github.com/JoseLArantes/time/commit/4969d8561c139361bf64542a99cd2472ce77941f))
* **macos:** add Toggl-style timer, responsive layout, auto-start daemon, and updated logos ([4f15e78](https://github.com/JoseLArantes/time/commit/4f15e7810e9ace86ce59fe64d9211c9203142037))
* **macos:** remove sample data, update transparent icons, and fix Accessibility detection ([73e096f](https://github.com/JoseLArantes/time/commit/73e096f544d26ac15eac1d94ed34998594a5cd85))
* prepare multi-platform structure, user-first README, and dynamic Pulse colors ([e53041c](https://github.com/JoseLArantes/time/commit/e53041cac1010a001789d63b985bbe1fd884df72))
* **storage:** seed macOS app catalog via compact TSV and optimize release size ([36dc4ac](https://github.com/JoseLArantes/time/commit/36dc4ac0b022d1c969598b197d22eee23e1942d7))
* **windows:** implement Windows collector, tray app, autostart, and packaging ([1a9f751](https://github.com/JoseLArantes/time/commit/1a9f7513e320fea9ad538b30c8af8c6326515956))


### Bug Fixes

* ci failures ([301b166](https://github.com/JoseLArantes/time/commit/301b166729ec093fdcc5ea64cf36305e0ecf0c4a))
* ci failures ([6e4a7d1](https://github.com/JoseLArantes/time/commit/6e4a7d1211ecaef7e0a90f5d44e4f80c86e89c65))
* ci failures ([59c3d62](https://github.com/JoseLArantes/time/commit/59c3d6234dfd3d0b527f6a70499a24821c64c302))
* **collector:** use CoreGraphics window list for live frontmost app detection ([d178344](https://github.com/JoseLArantes/time/commit/d178344c88a6f0e7da490e87d96c98b8d519e07c))
