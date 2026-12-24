# Changelog

## [0.3.1](https://github.com/cmglezpdev/reclaim/compare/v0.3.0...v0.3.1) (2026-12-24)


### Bug Fixes

* **ui:** show disabled checkboxes as disabled ([#40](https://github.com/cmglezpdev/reclaim/issues/40)) ([cbb0af4](https://github.com/cmglezpdev/reclaim/commit/cbb0af46bfa19cd3404519557f83ab143d0491f0))

## [0.3.0](https://github.com/cmglezpdev/reclaim/compare/v0.2.0...v0.3.0) (2026-12-23)


### Features

* **core:** clean items of any risk in one plan ([#39](https://github.com/cmglezpdev/reclaim/issues/39)) ([944ed4e](https://github.com/cmglezpdev/reclaim/commit/944ed4ea7ef8830ad08e147649dcadcce8ca2571))
* **ui:** put Rescan in a central orb and show what is inside each project ([#37](https://github.com/cmglezpdev/reclaim/issues/37)) ([9d21759](https://github.com/cmglezpdev/reclaim/commit/9d217592e951583fe258258155fe5a35fc6cb003))

## [0.2.0](https://github.com/cmglezpdev/reclaim/compare/v0.1.0...v0.2.0) (2026-12-18)


### Features

* **app:** bigger text, and zoom with Cmd + / Cmd − / Cmd 0 (small version) ([#26](https://github.com/cmglezpdev/reclaim/issues/26)) ([015d9ab](https://github.com/cmglezpdev/reclaim/commit/015d9ab7683b484681caf22c5d4070f836411d2f))
* **app:** show the last scan on launch, and scan again on the first launch of each day ([#27](https://github.com/cmglezpdev/reclaim/issues/27)) ([ad462f0](https://github.com/cmglezpdev/reclaim/commit/ad462f0eaaf9d5fb7e24b5f392fefc02e389a0f8))
* **install:** install and upgrade Reclaim with a curl | sh script ([#22](https://github.com/cmglezpdev/reclaim/issues/22)) ([59745c2](https://github.com/cmglezpdev/reclaim/commit/59745c26700a92107e5a32289362d4a428849fdc))
* **projects:** delete whole projects, and review the plan grouped by project ([#28](https://github.com/cmglezpdev/reclaim/issues/28)) ([8fe7d8f](https://github.com/cmglezpdev/reclaim/commit/8fe7d8ff8dde59d0129e4b270bba82d535a40f3a))
* **ui:** a History tab that lists everything Reclaim removed ([#33](https://github.com/cmglezpdev/reclaim/issues/33)) ([18bb79c](https://github.com/cmglezpdev/reclaim/commit/18bb79c445db5538ec03f0fc700833637c48edc2))
* **ui:** choose a light, dark or system theme ([#31](https://github.com/cmglezpdev/reclaim/issues/31)) ([ed67246](https://github.com/cmglezpdev/reclaim/commit/ed672468b27df0948c9547882c488bfc75273517))
* **ui:** icons for tools, languages, Docker images and projects, with a project icon picker ([#25](https://github.com/cmglezpdev/reclaim/issues/25)) ([f88ea60](https://github.com/cmglezpdev/reclaim/commit/f88ea605febb6d0e9c4dc7ab5af55000007afa50))
* **ui:** put the views in tabs centered in a top bar, not a sidebar ([#29](https://github.com/cmglezpdev/reclaim/issues/29)) ([8316baa](https://github.com/cmglezpdev/reclaim/commit/8316baa029f5b83d05ab92902c307fb431a4ec03))
* **ui:** search, filter and sort every section tab ([#34](https://github.com/cmglezpdev/reclaim/issues/34)) ([14dc3b6](https://github.com/cmglezpdev/reclaim/commit/14dc3b6e326afb9329bd06a777dd56004aa4f384))
* **ui:** split the Overview by what can go, grouped by kind ([#30](https://github.com/cmglezpdev/reclaim/issues/30)) ([f537b55](https://github.com/cmglezpdev/reclaim/commit/f537b55f0e74b81af109006483993103c52e6add))

## 0.1.0 (2026-12-17)


### Features

* **app:** use the Reclaim icon for the app bundle and the sidebar ([#3](https://github.com/cmglezpdev/reclaim/issues/3)) ([e05f2ab](https://github.com/cmglezpdev/reclaim/commit/e05f2ab551a479b9c5e707d6f893d9708b14d14e))
* **core:** add Item, Registry and Platform with tauri-specta bindings ([#1](https://github.com/cmglezpdev/reclaim/issues/1)) ([2d31cb0](https://github.com/cmglezpdev/reclaim/commit/2d31cb0fbf5b81fb69f238554194d29123bbc1d0))
* **core:** delete worktrees with git, after a backup in the repo ([#13](https://github.com/cmglezpdev/reclaim/issues/13)) ([3d80f77](https://github.com/cmglezpdev/reclaim/commit/3d80f778e20123452f224575332a853f6681b7c8))
* **core:** discover repos and projects anywhere in the home folder ([#8](https://github.com/cmglezpdev/reclaim/issues/8)) ([658d90d](https://github.com/cmglezpdev/reclaim/commit/658d90da68188a24800ed030807ff6859e38fc29))
* **core:** find build junk in projects and clean it per project or in bulk ([#9](https://github.com/cmglezpdev/reclaim/issues/9)) ([312b03d](https://github.com/cmglezpdev/reclaim/commit/312b03d77e28077a2d3832df85275b48314870bc))
* **core:** list every git worktree grouped by repo, with orphans, prunable ones and their facts ([#10](https://github.com/cmglezpdev/reclaim/issues/10)) ([7c1927a](https://github.com/cmglezpdev/reclaim/commit/7c1927ada9b6b04db2f67dcc1594fddf3a1f20bc))
* **core:** list tool caches from a TOML catalog and clean them with the tool's command ([#7](https://github.com/cmglezpdev/reclaim/issues/7)) ([51ee2ef](https://github.com/cmglezpdev/reclaim/commit/51ee2ef538aa474089e9d15b7ef730cb21129e5d))
* **core:** measure folders with live ScanEvent progress in the base UI ([#2](https://github.com/cmglezpdev/reclaim/issues/2)) ([bbe9c79](https://github.com/cmglezpdev/reclaim/commit/bbe9c79fb057c2a9e73e5b65e1dd9a5ed4866ac9))
* **core:** safe cleanup path with plan, re-check, measure and history ([#6](https://github.com/cmglezpdev/reclaim/issues/6)) ([53d38b2](https://github.com/cmglezpdev/reclaim/commit/53d38b2fe930c6eb47877f706e48b2eb87481060))
* **core:** say whether each worktree is safe to delete from its pull request on GitHub or Azure DevOps ([#11](https://github.com/cmglezpdev/reclaim/issues/11)) ([1199c51](https://github.com/cmglezpdev/reclaim/commit/1199c519b6efb2cd81fbdab86bfbd5f6163ba3bf))
* **docker:** list and clean Docker images, containers, volumes and build cache ([#15](https://github.com/cmglezpdev/reclaim/issues/15)) ([037c3c0](https://github.com/cmglezpdev/reclaim/commit/037c3c01ccfbdee21923eacd039c9c648799f1e5))
* **updates:** find new versions and update Reclaim in place from the sidebar ([#21](https://github.com/cmglezpdev/reclaim/issues/21)) ([177c20c](https://github.com/cmglezpdev/reclaim/commit/177c20c6a7b96df387e2b277c75c579e5395511c))


### Bug Fixes

* **app:** limit what the webview can do with a strict CSP and no opener access ([#19](https://github.com/cmglezpdev/reclaim/issues/19)) ([46e3e9b](https://github.com/cmglezpdev/reclaim/commit/46e3e9b79dd8348292ca128489a4a0d321c51005))
* **app:** recover from a failed scan and keep errors and selection current ([#17](https://github.com/cmglezpdev/reclaim/issues/17)) ([9ed3fa3](https://github.com/cmglezpdev/reclaim/commit/9ed3fa39bac5ea11dba4a844204867018375fde6))
* **core:** stop a scan when its page goes away or a newer scan starts ([#18](https://github.com/cmglezpdev/reclaim/issues/18)) ([7af1071](https://github.com/cmglezpdev/reclaim/commit/7af1071242cb94cad9e21ca0cae3d1ffd3db595c))
