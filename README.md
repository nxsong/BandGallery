# 邦邦图库 · BandGallery

在 Windows 上按乐队、角色和稀有度整理《少女乐团派对》和《交织的乐章》的卡面、Q 版小人及快照。非官方个人项目，使用 Rust 和 egui 开发。

[更新日志](https://github.com/nxsong/BandGallery/blob/main/CHANGELOG.md) · [所有版本](https://github.com/nxsong/BandGallery/releases)

## 下载与使用

从 [GitHub Releases](https://github.com/nxsong/BandGallery/releases/latest) 下载 Windows x64 便携包并解压，双击 `BandGallery.exe`。也可以单独下载同名程序。程序未做代码签名。请核对发布页和文件校验值。

首次启动按向导选择角色、两个独立目录、图库自动检测周期和主题。保存后只读取本地图库，点击「立即更新」才会开始首次手动下载。图库检测可选关闭、1 天、7 天、半个月或一个月。收至托盘后仍会检查，退出后停止。

- 选择乐队使用团色，选择成员切换至个人应援色。「多人」沿用乐队配色。返回「全部图片」或选择「跨团」即可恢复默认蓝色。
- 在图库按角色、星级或稀有度筛选。左右侧栏支持拖动调整宽度，双击分隔线恢复默认。
- 在下载任务查看活动记录、复查或按乐队打包。取消勾选不会删除已归档的图片。
- 设置中可以重新运行向导，更改下载目录、外观与关闭窗口时的行为。保留图库内的索引文件夹以便增量更新。

## 程序更新

首次设置完成后的下一次启动开始，程序默认每天检查一次本仓库的最新正式版。可以在「关于」关闭自动检查，或点击「检查更新」。检查失败后会在一小时后重试。

1.2.1 起，点击「立即更新」会从 GitHub Releases 下载新版并校验文件大小及 SHA-256。程序会等图库任务结束再安装。下载缓存位于 `%LOCALAPPDATA%\BandGallery\Updates`，原程序保留在同目录的 `.BandGallery-*.bak` 文件中。如果程序目录不可写，可打开下载目录手动替换。

「关于」提供以下选项。

- 自动下载并安装默认关闭。开启后，后台检查发现正式版时会自动安装。手动检查仍会先显示更新说明。
- 更新后自动重启默认开启。关闭后安装完会退出，下一次自行启动。
- 启动失败时自动回滚默认开启。自动重启时，如果新版无法启动或在首帧确认前退出，程序会尝试恢复旧版并重新打开。若新版仍在运行但 60 秒内未确认，保留备份并停止等待，不强行关闭进程。

1.0 和 1.1 用户升级到 1.2.1 需手动替换一次程序。

偏好保存在 `%LOCALAPPDATA%\BandGallery`。图库下载访问下方资料网站，程序检查与下载访问 GitHub。发布包不包含个人配置或图库。

## 资料来源

- [少女乐团派对](https://bandori.party/cards/)
- [交织的乐章](https://haneoka.org/intl/ja/)

请遵守来源网站的使用规则。游戏名称、图标、角色及相关素材的权利归各自权利人所有。本项目与游戏官方无关联。

## 本地构建

Windows x64 需要 Rust 稳定工具链、Visual Studio C++ 桌面开发工具及 Windows SDK。在可以使用 rc.exe 的 x64 Native Tools 命令提示符中运行以下命令。

```sh
cargo test --locked
cargo build --release --locked
```

生成文件为 `target/release/band-gallery.exe`。依赖声明见 [ThirdPartyNotices.txt](ThirdPartyNotices.txt)。
