<p align="center"><img src="../images/banner.png" alt="AllPeripheral：用一个本地应用管理不同品牌的键盘、鼠标、耳机和手柄" width="100%"></p>

<p align="center"><a href="https://www.bestpractices.dev/projects/18738"><img src="https://www.bestpractices.dev/projects/18738/badge" alt="OpenSSF Best Practices"></a></p>

<p align="center">
  <a href="https://github.com/IvelianK/AllPeripheral/releases">下载</a> ·
  <a href="https://iveliank.github.io/AllPeripheral/">在线演示</a> ·
  <a href="../devices.md">支持的设备</a> ·
  <a href="../../CONTRIBUTING.md#report-a-device">反馈您的设备</a> ·
  <a href="../verify.md">自行验证</a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="es.md">Español</a> · <b>简体中文</b> · <a href="ja.md">日本語</a> · <a href="ko.md">한국어</a> · <a href="de.md">Deutsch</a> · <a href="fr.md">Français</a> · <a href="it.md">Italiano</a> · <a href="pt.md">Português</a> · <a href="ru.md">Русский</a>
</p>

*本文译自[英文版 README](../../README.md)，如有出入，以英文版为准。[欢迎指正](../../CONTRIBUTING.md)。*

键盘、鼠标和耳机各来自不同品牌，通常就意味着要装三个程序，每个程序都有自己的服务在后台运行。AllPeripheral 是一个免费的开源替代方案：电脑上只运行一个小型服务，用一个页面配置所有设备。

**Alpha 版本**：到目前为止，只有两款设备在实机上测试过，且都是在 Windows 上。大部分代码由 AI 智能体编写，[具体做法见这里](../how-ai-was-used.md)。

- 无需账号，没有云服务，也没有遥测。只有在您启用新版本检查（默认关闭），或在 Linux 上用 fwupd 查找固件时，它才会联网，[您可以自行验证](../verify.md)。
- 只有一个 12 MB 的可执行文件，用 Rust 编写，不内置浏览器。空闲时占用 4 MB 专用内存，30 秒内仅使用 0.03 秒处理器时间（Windows 11）。
- 它从不写入固件，只写入设置、配置文件和宏。只要设备允许读取，首次更改前就会保存原始值，方便您恢复。
- 您的设置就是一个可以导出的文件，代码则是自由软件。

<picture>
  <source media="(prefers-color-scheme: light)" srcset="../images/keyboard-light.png">
  <img src="../images/keyboard-dark.png" alt="键盘页面：每个按键上都显示其触发深度">
</picture>

> [!IMPORTANT]
> 已在 Windows 上通过实机测试的设备：Razer Huntsman V3 Pro TKL 和 Logitech PRO X SUPERLIGHT 2c。同样未在实机上测试的还有：USB 适配器、摄像头、除 Xbox Series X 手柄以外的手柄振动、手柄模拟、Equalizer APO，以及通过 fwupd 更新固件。上述两款设备上尚未测试的内容：宏回放、单个按键的颜色、重新连接、从睡眠中唤醒，以及与 Synapse 或 G HUB 同时运行。对其他设备的支持来自其他自由软件项目公开的成果，还有待拥有这些设备的人来测试。应用会将它们标为未测试，并在首次更改前征求确认。[告诉我们您的设备用起来如何](../../CONTRIBUTING.md#report-a-device)。

## 可以更改的内容

| | 视型号而定 |
|---|---|
| **键盘** | 灯光和单个按键的颜色、每个按键的功能、触发点、Rapid Trigger、SOCD（Razer 称为 Snap Tap）、宏、板载配置文件 |
| **鼠标** | DPI 及其档位、回报率、抬起距离、按键、滚轮、传感器、灯光、宏、板载配置文件、电池 |
| **耳机** | 均衡器、侧音、麦克风、游戏/聊天混音、降噪、自动关机、灯光、电池 |
| **有线耳机 USB 适配器** | 分频段均衡器，可调节每个频段的频率和宽度，保存在适配器中 |
| **手柄**（Xbox、PlayStation、Nintendo 及兼容产品） | 按键、摇杆和漂移测试，振动、灯光、死区、曲线、扳机、各按键的功能 |
| **直播控制台**（Elgato Stream Deck、Ajazz、Mirabox 及同类产品） | 各按键、旋钮或踏板的功能，文字和颜色，亮度 |
| **摄像头** | 曝光、颜色、对焦、变焦、视场角和 HDR，配置文件，带网格和直方图的预览 |

每台设备都有带示意图的页面：点击按键、键位或滚轮即可更改其功能。其他设置放在卡片中，可以移动、调整大小和隐藏；概览页汇集了设备、音频和场景。您可以搜索任意设置（Ctrl+K）、撤销更改、测试按键，还可以让所有设备使用相同灯光，或在锁屏时关闭灯光；在 Windows 上，电脑闲置时也可以关闭。您还可以在夜间按自选时段关闭灯光，或用快捷键关闭。

可配置的按键还可以启动快捷键、场景或程序的宏。这些宏仅适用于 Windows，默认关闭。设置快捷键时，可以直接创建它需要的场景或宏。

直播控制台的按键与快捷键功能相同：切换配置文件、应用场景、切换音频、将麦克风静音、关闭灯光、更改设置、启动宏或打开某个项目。程序会在按键上绘制其功能的名称，或您选择的文字和颜色；不支持使用自己的图片。每个配置文件都会保存所有按键，因此设置一个切换直播控制台配置文件的按键，就能实现分页。屏幕会随其他灯光一起关闭。电脑锁定时，按键只能更改页面、亮度、灯光和音频输出。程序关闭后，设备会恢复自带的画面。请先关闭厂商的程序，否则两个程序会响应相同的按键。在不报告是否已锁定的 Linux 系统上（没有 logind），始终受此限制：按键不能打开任何项目，不能启动宏或场景，也不能将麦克风静音。这些设备均尚未在实机上测试。

部分型号有第二层功能，在按住某个按键时生效：键盘上是 Fn，鼠标上是 G-Shift（Logitech）、Hypershift（Razer）或 Easy-Shift（ROCCAT）。即使不认识某个键盘、鼠标或耳机的型号，它也有自己的页面：其按键可以启动宏、场景、程序和切换音频；在 Windows 上，鼠标的中键和侧键也可以。这些由电脑完成，设备内部不会有任何更改。如果已认识的设备无法打开，概览页会说明原因：其他程序正在使用它，或缺少权限。每个设备还有一个**保存**按钮，会列出未能保存的内容及原因。

桌面上的其他设备也有各自的页面，不用的页面可以关闭：

- **声音：** 每个输出设备和麦克风的音量、平衡和默认设备设置，以及扬声器测试和麦克风测试。如果安装 [Equalizer APO](https://sourceforge.net/projects/equalizerapo/)，还可以使用适用于整台电脑的均衡器、噪声抑制和变声效果。它是可选的。
- **麦克风：** 每个麦克风的音量、平衡和默认设备设置、实时测试，以及系统提供时的麦克风加强和自动增益。耳机为自带麦克风保存的设置也在这里。安装 Equalizer APO 后，任何麦克风都可以使用人声预设。
- **灯光：** 为所有设备应用同一种灯效、调色板或已保存的灯光。
- **手柄：** 死区、曲线和按键更改需要开启模拟。模拟默认关闭，并使用由您自行安装的驱动程序。[许多游戏禁止使用模拟](../anti-cheat.md)。设备列表中的型号自身就能保存这些设置，无需模拟。
- **更新：** 每台设备当前的版本及其厂商的官方页面。在 Linux 上还可以通过 fwupd 安装固件。

此外还有：每台设备的自定义配置文件（可逐个以文件分享）、导出和导入、开机自启、十种可自定义颜色、透明度和尺寸的主题，以及十种语言。

点击时钟旁的图标会打开一个小面板，显示每台设备的配置文件和电量，以及系统的音频设备。将鼠标指向图标会显示所有设备的电量；图标还可以显示某一台设备的电量或最低电量，以代替徽标（在 macOS 上显示在徽标旁边）：请在**偏好设置 > 图标显示电量**中选择。全局快捷键可以切换配置文件，提高、降低或切换设备的某项设置（DPI、亮度、侧音），切换默认的音频输出或输入（用于声音、通话或两者），静音麦克风，还能打开程序、文件或网页；场景则可以一次更改多项内容。在 Linux 和 macOS 上，面板就是图标的菜单。均衡器自带六条现成曲线，也能保存您自己的曲线。

<table>
  <tr>
    <td colspan="2"><img src="../images/overview-dark.png" alt="概览页面：设备、音频、麦克风和场景"></td>
  </tr>
  <tr>
    <td><img src="../images/mouse-dark.png" alt="鼠标页面，包含 DPI、抬起距离和回报率"></td>
    <td><img src="../images/headset-dark.png" alt="耳机页面，包含均衡器"></td>
  </tr>
  <tr>
    <td><img src="../images/controllers-dark.png" alt="手柄页面，包含按键和摇杆测试"></td>
    <td><img src="../images/sound-dark.png" alt="声音页面，包含每个输出和麦克风"></td>
  </tr>
</table>

截图中显示的是示例设备，与[在线演示](https://iveliank.github.io/AllPeripheral/)中的相同。演示在浏览器中运行，不会触及您的设备。其中的耳机未经测试。

## 支持的设备

**[在完整列表中搜索您的型号](../devices.md)**，查看每款设备可以更改哪些内容，以及是否经过测试。

支持来自 300 多个品牌的 2900 多款型号：

| | 型号最多的品牌 |
|---|---|
| **鼠标**（950 多款） | ATK、Razer、Rapoo、SteelSeries、DAREU、ASUS、Corsair、VXE、VGN、Logitech、ROCCAT、Attack Shark、MCHOSE |
| **键盘**（1700 多款） | Razer、Akko、Royal Kludge、Attack Shark、HATOR、Corsair、Epomaker、YUNZII、FL ESPORTS、CHERRY、MonsGeek、KeyCool、ASUS |
| **耳机和音频设备**（200 多款） | SteelSeries、Razer、Corsair、HyperX、Logitech、ASUS、MCHOSE、Audeze，以及 FiiO、Moondrop、Tanchjim 等品牌的 USB 适配器 |
| **手柄**（16 款） | GameSir、Razer、Flydigi、8BitDo、Logitech、BIGBIG WON、EasySMX 和索尼 DualSense Edge，即自身能保存设置的型号 |
| **直播控制台**（40 多款） | Elgato、Ajazz、Mirabox、Soomfon、Mad Dog、Mars Gaming |
| **鼠标垫、底座和支架**（40 多款） | Razer、SteelSeries、ASUS、Cooler Master、Corsair、ROCCAT：仅支持灯光 |

不同型号可更改的内容差别很大。其中约 500 款只支持灯光或电池电量，安装前请先查一下您的型号。

有两个驱动无需型号列表即可工作，因为设备会自行说明支持哪些功能：一个用于 Logitech HID++，另一个用于采用 VIA 或 Vial 固件的键盘，不限品牌。后者尚未在实机上测试。2000 多款 VIA 键盘已内置布局图，其余的需要定义文件。遵循 Windows 11 动态光效标准（HID LampArray）的设备，其灯光同样无需列表即可使用，也尚未在实机上测试。设置按型号保存：同时连接的两台完全相同的设备会显示为一台，第二台设备会使用第一台的设置和原始值。不过，多台 Stream Deck 可以分别识别。如果列表中没有您的设备，可以[申请添加支持](https://github.com/IvelianK/AllPeripheral/issues/new?template=device.yml)。

## 安装

**Windows 10 和 11**：从[最新发行版](https://github.com/IvelianK/AllPeripheral/releases)下载安装程序。安装时不会要求管理员权限。安装程序尚未签名，Windows 可能会显示警告，请在打开前[检查文件](../verify.md)。要再次打开页面，请使用时钟旁的图标或“开始”菜单。要卸载，请前往**设置 > 应用**。

**Linux**：从[最新发行版](https://github.com/IvelianK/AllPeripheral/releases)下载适合您的发行版的 `.deb`、`.rpm`、`.apk` 或 `.pkg.tar.zst`，其他发行版请下载 `.tar.gz`。软件包中包含 udev 规则，用于授予您的用户访问设备的权限；使用 `.tar.gz` 时需要自行复制这些规则。采用 VIA 或 Vial 的键盘可能需要[单独添加一行规则](../packaging.md#keyboards-with-via-or-vial)。此后，只要您在这台电脑上本地登录，任何以您的用户身份运行的程序都能与规则中的设备通信，键盘也不例外。目前还没有人在 Linux 上用真实设备试过。[已检查的系统及检查方式](../packaging.md)。

**macOS 11 或更高版本**：从[最新版本](https://github.com/IvelianK/AllPeripheral/releases)下载 `macos-universal.zip`，适用于 Apple 芯片和 Intel。它能在 GitHub 的 Mac 上启动，但还没有人在 Mac 上用真实设备试过。它没有 Apple 证书签名，因此 macOS 首次会阻止它：[如何打开以及需要哪项权限](../packaging.md#macos)。

使用前请关闭厂商的软件：两个程序同时与同一设备通信会互相干扰。如果您不需要厂商软件的固件更新，也不需要 AllPeripheral 尚缺的功能，可以将其卸载。保存在设备自身内存中的设置，在退出 AllPeripheral 后依然有效；其余设置则需要它保持运行。

## 工作原理

```mermaid
flowchart LR
  P["浏览器中的页面"] <-->|"127.0.0.1，需密钥"| S["AllPeripheral 服务"]
  S <-->|HID| K["键盘"]
  S <-->|HID| M["鼠标"]
  S <-->|HID| H["耳机"]
  S --- F[("您的设置，存于文件中")]
```

1. 它通过 USB 标识符识别您的设备。有些设备（例如 Logitech HID++ 和 VIA 设备）会自行说明支持哪些功能；其余设备则使用各型号对应的表。
2. 每项更改都会先检查再发送，如果设备允许，还会重新读取以确认。无法读取的内容会加以标注：许多耳机只接受更改。
3. 按照设计，在您连接设备、登录或唤醒电脑时，它会重新应用您的设置。重新连接和唤醒尚未在真实设备上测试。

它不会安装驱动程序，也不会查看其他进程。它通过 XInput、evdev 或 HID 读取手柄，通过系统的控制项操作摄像头。它会在时钟旁保留一个图标，页面可以随时关闭。

在终端中，`--background` 可在不打开浏览器的情况下启动它，`--quit` 可关闭正在运行的实例。

`allperipheral --restore [文件]` 会使用设置的最近一份副本或指定的文件启动。重复执行会在最近两份之间切换。副本位于 `config.json` 旁边，版本变化时会自动创建。请勿将它用于他人提供的文件：请在“偏好设置”中导入，那里会先显示文件包含的内容。

`--scene "名称"` 会在正在运行的实例中应用场景，可用于桌面快捷方式、Stream Deck 或计划任务。场景页面上有一个按钮，可复制完整命令；在 PowerShell 中，请在前面加上 `&`。命令会等到场景应用完毕再结束：全部成功返回 0，有操作失败返回 1，AllPeripheral 未运行返回 2，没有该名称的场景返回 3，两分半钟后仍未完成返回 4。

`--set 设备 设置 更改` 会在正在运行的实例中更改一项设置，输出它现在的值，并返回与上面相同的数字；如果设备、设置或更改无效，则返回 3。设备可以用 `--status` 中的标识符或名称指定；如果该设置不存在，会列出现有的设置。更改可以是：

| 更改 | 作用 |
|---|---|
| `800`、`on`、`off` 或某个选项 | 设为该值 |
| `+100` 或 `-100` | 提高或降低该值，直到其上限或下限 |
| `800 1600 3200` | 每次使用时切换到列表中的下一个值 |
| `next` 或 `previous` | 下一个或上一个选项 |
| `=-3` | 设为负值 |

例如 `allperipheral --set "Razer Huntsman V3 Pro TKL" brightness +10`。在快捷键页面上，可以为更改设置的快捷键复制完整命令。没有人测试过的型号，只有在您于其页面上接受提示之后，才能从这里更改。

`--status` 以 JSON 格式输出您的设备，包括电量、是否正在充电和配置文件，可用于状态栏或脚本。成功返回 0，AllPeripheral 未运行返回 2，有操作失败返回 1。在 Windows 上，请将输出传给其他程序或文件，例如 `allperipheral --status | ConvertFrom-Json`。

## 游戏与反作弊

AllPeripheral 不会读取游戏，也不会注入代码，但没有任何程序能保证反作弊系统会作何反应。即使 Snap Tap 和宏由设备自身运行，也可能违反游戏规则。[开始游戏前请阅读此文](../anti-cheat.md)。

## 安全与隐私

- 私下报告漏洞：[SECURITY.md](../../SECURITY.md)。
- 存储哪些内容、存在何处：[PRIVACY.md](../../PRIVACY.md)。宏以未加密方式存储，因此请勿录制密码。
- 如何验证下载的文件，以及确认没有任何数据离开您的电脑：[docs/verify.md](../verify.md)。

这些协议并非官方协议。错误的命令可能导致设备配置出错，最坏的情况下会使设备无法使用，还可能涉及设备的保修条款。如[许可证](../../LICENSE)第 15 至 17 条所述，在法律允许的范围内，AllPeripheral 不提供任何担保。这不会限制法律赋予您的权利。

## 与其他项目的比较

其他项目在各自领域更为成熟，也可能更适合您：

| 如果您想要 | 可以看看 |
|---|---|
| 控制整台电脑的灯光，并支持灯效和插件 | [OpenRGB](https://openrgb.org) |
| 在 Linux 上使用 Razer 设备，并配有专门的驱动程序 | [OpenRazer](https://openrazer.github.io) 搭配 [Polychromatic](https://polychromatic.app) |
| 在 Linux 上使用 Logitech 设备，并支持接收器配对和规则 | [Solaar](https://pwr-solaar.github.io/Solaar/) |
| 在 Linux 上使用游戏鼠标，并从发行版的软件包安装 | [Piper](https://github.com/libratbag/piper) |
| 通过命令行或脚本控制耳机 | [HeadsetControl](https://github.com/Sapd/HeadsetControl) |
| 在网页中配置鼠标和键盘，无需安装任何东西 | [OpenMouse](https://github.com/OpenMouse-Project/openmouse) |

AllPeripheral 适合想用一个没有账号、没有云服务的程序来管理键盘、鼠标、耳机和手柄的人。

## 如何使用 AI

大部分代码由 AI 智能体在维护者的指导下编写。智能体被要求绝不凭记忆写下协议中的任何一个字节，但这只是规则，并非证明，因此每个驱动都注明了来源，供您对照；每项更改都要通过同样的测试；另有独立的智能体设法证明这些工作有误；只有在真实设备上验证过才算已测试。大部分设备支持是在很短的时间内写成的，尚无独立人士审查过。[完整方法及其局限](../how-ai-was-used.md)。

## 构建与贡献

```sh
cargo test
cargo build --release --locked
```

需要 Rust 1.89 或更高版本（可从 [rustup](https://rustup.rs) 安装）和 C 编译器。无论是测试设备、翻译还是修复错误，我们都欢迎：请从 [CONTRIBUTING.md](../../CONTRIBUTING.md) 开始。

## 致谢

本项目之所以存在，是因为其他人公开了他们的研究所得：[OpenRazer](https://github.com/openrazer/openrazer)、[OpenRGB](https://github.com/CalcProgrammer1/OpenRGB)、[Solaar](https://github.com/pwr-Solaar/Solaar)、[libratbag](https://github.com/libratbag/libratbag)、[HeadsetControl](https://github.com/Sapd/HeadsetControl)、[EasyRazer](https://github.com/janeblower/easyrazer)、[QMK](https://github.com/qmk/qmk_firmware)、[Hubless](https://github.com/Ynnad242/hubless) 以及[更多项目](../../THIRD_PARTY.md)。本项目的构想受到了 [OpenMouse](https://github.com/OpenMouse-Project/openmouse) 的启发。

## 商标

AllPeripheral 是独立项目，与任何厂商均无关联，也未获得任何厂商的赞助或认可。品牌、产品和功能的名称归各自所有者所有，此处仅用于说明本应用与哪些设备兼容。“兼容”是指应用中包含该设备的协议，无论是否经过测试，并不表示已获得其厂商认证。[更多详情](../trademarks.md)。

## 许可证

GPL-3.0。我们自己的代码采用 GPL-3.0-or-later；改编自 HeadsetControl、OpenLinkHub、VIA 以及 THIRD_PARTY.md 中标为 GPL-3.0-only 的其他项目的部分采用 GPL-3.0-only。改编自 MIT 和 Apache-2.0 项目的部分，其原有声明保留在 [THIRD_PARTY.md](../../THIRD_PARTY.md) 中。每个文件都注明了各自的许可证。
