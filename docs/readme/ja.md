<p align="center"><img src="../images/banner.png" alt="AllPeripheral：さまざまなブランドのキーボード、マウス、ヘッドセットを1つのローカルアプリで" width="100%"></p>

<p align="center"><a href="https://www.bestpractices.dev/projects/18738"><img src="https://www.bestpractices.dev/projects/18738/badge" alt="OpenSSF Best Practices"></a></p>

<p align="center">
  <a href="https://github.com/IvelianK/AllPeripheral/releases">ダウンロード</a> ·
  <a href="https://iveliank.github.io/AllPeripheral/">ライブデモ</a> ·
  <a href="../devices.md">対応デバイス</a> ·
  <a href="../../CONTRIBUTING.md#report-a-device">デバイスを報告</a> ·
  <a href="../verify.md">自分で確かめる</a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="es.md">Español</a> · <a href="zh.md">简体中文</a> · <b>日本語</b> · <a href="ko.md">한국어</a> · <a href="de.md">Deutsch</a> · <a href="fr.md">Français</a> · <a href="it.md">Italiano</a> · <a href="pt.md">Português</a> · <a href="ru.md">Русский</a>
</p>

*これは[英語版README](../../README.md)の翻訳です。内容が異なる場合は英語版が優先されます。[訂正を歓迎します](../../CONTRIBUTING.md)。*

キーボード、マウス、ヘッドセットのブランドがばらばらだと、たいていはソフトも3つ必要になり、それぞれが独自のサービスをバックグラウンドで動かします。AllPeripheralは、その代わりになる無料のオープンソースソフトウェアです。コンピューター上で動く小さなサービス1つと、すべてをまとめて設定できるページ1つで構成されています。

**アルファ版です。** これまでに実機で検証したデバイスは2台だけで、どちらもWindows上です。コードの大部分はAIエージェントが書きました。[その進め方はこちら](../how-ai-was-used.md)。

- アカウントもクラウドもテレメトリーもありません。インターネットに接続するのは、新しいバージョンの確認をオンにしたとき（初期設定ではオフ）と、Linuxでfwupdを使ってファームウェアを確認するときだけです。[それを自分で確かめられます](../verify.md)。
- Rustで書かれた8 MBの実行ファイル1つだけで、ブラウザーは内蔵していません。待機時のプライベートメモリーは3 MBで、30秒間に使ったプロセッサー時間は0.03秒でした（Windows 11）。
- ファームウェアは決して書き換えません。書き込むのは設定、プロファイル、マクロだけです。デバイスから読み取れる場合は、最初の変更の前に元の値を保存するので、元に戻せます。
- 設定はエクスポートできるファイルで、コードは自由ソフトウェアです。

<picture>
  <source media="(prefers-color-scheme: light)" srcset="../images/keyboard-light.png">
  <img src="../images/keyboard-dark.png" alt="キーボードのページ。各キーにアクチュエーションの深さが表示されている">
</picture>

> [!IMPORTANT]
> Windows上の実機で検証済みなのは、Razer Huntsman V3 Pro TKLとLogitech PRO X SUPERLIGHT 2cです。USBアダプター、カメラ、Xbox Series X以外のコントローラーの振動、コントローラーのエミュレーション、Equalizer APO、fwupdによるファームウェアのアップデートも、実機では検証していません。上記の2台でも、マクロの再生、キーごとの色、再接続、スリープからの復帰、SynapseやG HUBとの同時使用はまだ検証していません。その他のデバイスへの対応は、ほかの自由ソフトウェアプロジェクトが公開した成果に基づくもので、実機を持っている方による検証を待っています。アプリではそれらを未検証と表示し、最初の変更の前に確認を求めます。[お使いのデバイスでの動作をお知らせください](../../CONTRIBUTING.md#report-a-device)。

## 変更できる項目

| | モデルによって異なります |
|---|---|
| **キーボード** | ライティングとキーごとの色、各キーの機能、アクチュエーションポイント、Rapid Trigger、SOCD（RazerではSnap Tap）、マクロ、オンボードプロファイル |
| **マウス** | DPIとその段階、ポーリングレート、リフトオフディスタンス、ボタン、ホイール、センサー、ライティング、マクロ、オンボードプロファイル、バッテリー |
| **ヘッドセット** | イコライザー、サイドトーン、マイク、ゲーム/チャットミックス、ノイズキャンセリング、自動電源オフ、ライティング、バッテリー |
| **有線イヤホン用USBアダプター** | バンドごとのイコライザー（それぞれの周波数と幅も調整可能）。アダプターに保存 |
| **コントローラー**（Xbox、PlayStation、Nintendo、互換品） | ボタン、スティック、ドリフトのテスト、振動、ライト、デッドゾーン、カーブ、トリガー、各ボタンの動作 |
| **カメラ** | 露出、色、ピント、ズーム、視野角、HDR、プロファイル、グリッドとヒストグラム付きのプレビュー |

デバイスごとに図の付いたページがあり、ボタン、キー、ホイールを押すとその機能を変更できます。ほかの設定はカードにまとめられ、移動、サイズ変更、非表示ができます。概要ページにはデバイス、オーディオ、シーンが集まっています。設定の検索（Ctrl+K）、変更の取り消し、ボタンとキーのテスト、全デバイスへの同じライトの適用、画面ロック中の消灯、Windowsではコンピューターを使っていないときの消灯にも対応しています。

設定可能なボタンやキーには、ショートカット、シーン、プログラムのマクロの実行も割り当てられます。このマクロはWindows専用で、初期設定ではオフです。ショートカットの設定中に、必要なシーンやマクロをその場で作成できます。

一部のモデルには、キーやボタンを押している間だけ有効になる2つ目の機能レイヤーがあります。キーボードではFn、マウスではG-Shift（Logitech）、Hypershift（Razer）、Easy-Shift（ROCCAT）です。接続中のデバイスを設定できない場合は、概要ページに理由とともに表示されます。まだ対応していないモデルである、別のプログラムが使用中である、権限がない、のいずれかです。

デスクまわりのほかの機器のためのページもあり、使わないページはオフにできます。

- **サウンド：** 各出力とマイクの音量、バランス、既定のデバイスの設定、スピーカーテスト、マイクテスト。[Equalizer APO](https://sourceforge.net/projects/equalizerapo/)をインストールすると、コンピューター全体のイコライザー、ノイズ低減、ボイスエフェクトも使えます。インストールは任意です。
- **ライト：** 1つのエフェクト、パレット、または保存したライト設定を、すべてのデバイスに適用します。
- **コントローラー：** デッドゾーン、カーブ、ボタンの変更にはエミュレーションが必要です。エミュレーションは初期設定ではオフで、自分でインストールするドライバーを使います。[多くのゲームで禁止されています](../anti-cheat.md)。
- **アップデート：** 各デバイスの現在のバージョンと、メーカーの公式ページ。Linuxでは、fwupdを使ってファームウェアをインストールすることもできます。

このほか、デバイスごとの独自プロファイル、エクスポートとインポート、コンピューター起動時の自動起動、色、透明度、サイズを自由に変えられる10種類のテーマ、10言語の表示に対応しています。

時計の横のアイコンから、各デバイスのプロファイルとバッテリー残量、システムのオーディオデバイスをまとめた小さなパネルを開けます。グローバルショートカットで、プロファイルの切り替え、既定の音声出力や入力の切り替え（音声用、通話用、または両方）、マイクのミュートができ、シーンを使うと複数の変更を一度に行えます。LinuxとmacOSでは、パネルの代わりにアイコンのメニューを使います。イコライザーには6種類のカーブが用意されていて、自分のカーブも保存できます。

<table>
  <tr>
    <td colspan="2"><img src="../images/overview-dark.png" alt="概要ページ：デバイス、オーディオ、マイク、シーン"></td>
  </tr>
  <tr>
    <td><img src="../images/mouse-dark.png" alt="マウスのページ。DPI、リフトオフディスタンス、ポーリングレートの設定"></td>
    <td><img src="../images/headset-dark.png" alt="ヘッドセットのページ。イコライザーの設定"></td>
  </tr>
  <tr>
    <td><img src="../images/controllers-dark.png" alt="コントローラーのページ。ボタンとスティックのテスト"></td>
    <td><img src="../images/sound-dark.png" alt="サウンドのページ。各出力とマイク"></td>
  </tr>
</table>

スクリーンショットに写っているのはサンプルのデバイスで、[ライブデモ](https://iveliank.github.io/AllPeripheral/)と同じものです。デモはブラウザー内で動作し、お使いのデバイスには触れません。このヘッドセットは未検証です。

## 対応デバイス

**[全リストからモデルを探す](../devices.md)**：各モデルで変更できる項目と、検証済みかどうかを確認できます。

130を超えるブランドの1200以上のモデルに対応しています。

| | モデル数の多いブランド |
|---|---|
| **マウス**（550以上） | Razer、SteelSeries、ASUS、Corsair、ATK、Attack Shark、MCHOSE、Redragon、VGN、VXE、Pulsar、Keychron |
| **キーボード**（450以上） | Razer、Royal Kludge、Corsair、ASUS、Madlions、CHERRY、Lenovo、SteelSeries、Cooler Master、DrunkDeer、HATOR、ROCCAT、AULA |
| **ヘッドセットとオーディオ**（150以上） | SteelSeries、Razer、HyperX、Logitech、Corsair、ASUS、MCHOSE、Audeze、およびFiiO、Moondrop、TanchjimなどのUSBアダプター |

変更できる範囲はモデルによって大きく異なります。約300モデルでは、ライティングかバッテリー残量だけです。インストールする前に、お使いのモデルを確認してください。

リストに頼らず動作するドライバーが2つあります。デバイス自身が対応機能を知らせてくれるためです。1つはLogitech HID++用、もう1つはブランドを問わずVIAまたはVialファームウェアを搭載したキーボード用です。後者は実機では未検証です。設定はモデルごとに保存されます。まったく同じデバイスを2台同時に接続すると1台として表示され、2台目には1台目の設定と元の値が使われます。お使いのモデルが見つからなければ、[対応をリクエストしてください](https://github.com/IvelianK/AllPeripheral/issues/new?template=device.yml)。

## インストール

**Windows 10と11。** [最新リリース](https://github.com/IvelianK/AllPeripheral/releases)からインストーラーをダウンロードしてください。管理者権限は求められません。まだ署名されていないため、Windowsが警告を表示することがあります。開く前に[ファイルを確認](../verify.md)してください。ページをもう一度開くには、時計の横のアイコンかスタートメニューを使います。削除するには、**設定 > アプリ**を使います。

**Linux。** [最新リリース](https://github.com/IvelianK/AllPeripheral/releases)から、お使いのディストリビューションに合う`.deb`、`.rpm`、`.apk`、`.pkg.tar.zst`のいずれかを、それ以外の場合は`.tar.gz`をダウンロードしてください。パッケージには、ユーザーにデバイスへのアクセスを許可するudevルールが含まれています。`.tar.gz`の場合は自分でコピーします。VIAまたはVialのキーボードでは、[専用の行](../packaging.md#keyboards-with-via-or-vial)が必要になることがあります。ルールを入れると、そのコンピューターに直接ログインしている間、自分のユーザー権限で動くすべてのプログラムが、ルールに含まれるデバイスと通信できるようになります。キーボードも例外ではありません。Linuxで実際のデバイスを使って試した人はまだいません。[確認済みのシステムとその確認方法](../packaging.md)。

**macOS。** Macで試した人がまだいないため、ダウンロードは用意していません。[コードからビルドすることはできます](../packaging.md#macos)。

使う前にメーカーのソフトを終了してください。2つのプログラムが同じデバイスと通信すると、互いに干渉します。メーカーのソフトによるファームウェア更新や、AllPeripheralにない機能が不要であれば、アンインストールしてもかまいません。デバイス本体のメモリーに保存された設定は、AllPeripheralを終了しても残ります。それ以外の設定には、AllPeripheralが動作している必要があります。

## 仕組み

```mermaid
flowchart LR
  P["ブラウザーのページ"] <-->|"127.0.0.1、アクセスキー付き"| S["AllPeripheralサービス"]
  S <-->|HID| K["キーボード"]
  S <-->|HID| M["マウス"]
  S <-->|HID| H["ヘッドセット"]
  S --- F[("設定（ファイルに保存）")]
```

1. USB識別子でデバイスを認識します。Logitech HID++やVIAのように、対応機能を自ら知らせるデバイスもあります。それ以外はモデルごとの表を使います。
2. 変更は1つずつ検査してから送信し、デバイスが対応していれば読み直して確認します。読み取れない項目にはその旨を表示します。変更を受け付けるだけのヘッドセットも多くあります。
3. デバイスの接続時、サインイン時、コンピューターのスリープ復帰時に、設定を再適用するように作られています。再接続とスリープ復帰は、まだ実機で検証していません。

ドライバーをインストールしたり、ほかのプロセスを調べたりすることはありません。コントローラーはXInput、evdev、HIDのいずれかで読み取り、カメラはシステムの調整機能を通じて扱います。時計の横にアイコンが残るので、ページはいつ閉じてもかまいません。

ターミナルからは、`--background`でブラウザーを開かずに起動し、`--quit`で実行中のAllPeripheralを終了できます。

`--scene "名前"`は、実行中のAllPeripheralでシーンを適用します。デスクトップのショートカット、Stream Deck、スケジュールされたタスクから使えます。シーンのページには、コマンド全体をコピーするボタンがあります。PowerShellでは先頭に`&`を付けてください。シーンの適用が終わるまで待ち、成功なら0、何かが失敗したら1、AllPeripheralが実行されていなければ2、その名前のシーンがなければ3、2分半たっても終わらなければ4で終了します。

## ゲームとアンチチート

AllPeripheralはゲームを読み取ることも、コードを注入することもありません。ただし、アンチチートがどう反応するかは、どのプログラムにも保証できません。Snap Tapやマクロは、デバイス自体が実行する場合でも、ゲームの規約に違反することがあります。[プレイする前にお読みください](../anti-cheat.md)。

## セキュリティとプライバシー

- 脆弱性を非公開で報告する：[SECURITY.md](../../SECURITY.md)。
- 何がどこに保存されるか：[PRIVACY.md](../../PRIVACY.md)。マクロは暗号化されずに保存されるので、パスワードは記録しないでください。
- ダウンロードしたファイルと、コンピューターから何も送信されないことを確かめる方法：[docs/verify.md](../verify.md)。

使用しているプロトコルは公式のものではありません。誤ったコマンドによって、デバイスの設定がおかしくなったり、最悪の場合は使えなくなったりするおそれがあります。デバイスの保証条件が関わってくることもあります。AllPeripheralは、[ライセンス](../../LICENSE)の第15条から第17条にあるとおり、法律で認められる範囲において無保証で提供されます。これは、法律で認められたあなたの権利を制限するものではありません。

## ほかのプロジェクトとの比較

それぞれの分野でより成熟したプロジェクトがあり、そちらのほうが合っているかもしれません。

| やりたいこと | プロジェクト |
|---|---|
| コンピューター全体のライティングを、エフェクトやプラグインも使って制御する | [OpenRGB](https://openrgb.org) |
| LinuxでRazer製品を専用ドライバーで使う | [OpenRazer](https://openrazer.github.io)と[Polychromatic](https://polychromatic.app) |
| LinuxでLogitech製品を使い、レシーバーのペアリングやルールも設定する | [Solaar](https://pwr-solaar.github.io/Solaar/) |
| Linuxでゲーミングマウスを、ディストリビューションのパッケージから導入して使う | [Piper](https://github.com/libratbag/piper) |
| ヘッドセットをコマンドラインやスクリプトから操作する | [HeadsetControl](https://github.com/Sapd/HeadsetControl) |
| 何もインストールせず、Webページからマウスとキーボードを設定する | [OpenMouse](https://github.com/OpenMouse-Project/openmouse) |

AllPeripheralは、キーボード、マウス、ヘッドセットを、アカウントもクラウドも使わない1つのプログラムで扱いたい人のためのものです。

## AIをどう使ったか

コードの大部分は、メンテナーの指示のもとでAIエージェントが書きました。エージェントには、プロトコルを1バイトたりとも記憶を頼りに書かないよう指示しています。これは規則であって証明ではないため、照合できるように各ドライバーに出典を明記しています。すべての変更は同じテストに合格しており、別のエージェントが成果物の誤りを立証しようと試みます。検証済みと見なすのは、実機で確かめたものだけです。デバイス対応の大部分はごく短期間で書かれ、第三者によるレビューはまだ受けていません。[方法の全容とその限界](../how-ai-was-used.md)。

## ビルドと貢献

```sh
cargo test
cargo build --release --locked
```

必要なのは、Rust 1.89以降（[rustup](https://rustup.rs)から入手）とCコンパイラーです。デバイスの検証、翻訳、バグ修正のいずれも歓迎します。まずは[CONTRIBUTING.md](../../CONTRIBUTING.md)をご覧ください。

## 謝辞

このプロジェクトがあるのは、先人たちが得た知見を公開してくれたおかげです：[OpenRazer](https://github.com/openrazer/openrazer)、[OpenRGB](https://github.com/CalcProgrammer1/OpenRGB)、[Solaar](https://github.com/pwr-Solaar/Solaar)、[libratbag](https://github.com/libratbag/libratbag)、[HeadsetControl](https://github.com/Sapd/HeadsetControl)、[EasyRazer](https://github.com/janeblower/easyrazer)、[QMK](https://github.com/qmk/qmk_firmware)、[Hubless](https://github.com/Ynnad242/hubless)、[その他多数](../../THIRD_PARTY.md)。アイデアは[OpenMouse](https://github.com/OpenMouse-Project/openmouse)から着想を得ました。

## 商標

AllPeripheralは独立したプロジェクトであり、いかなるメーカーとも提携しておらず、後援や承認も受けていません。ブランド、製品、機能の名称は各権利者に帰属し、互換性のあるデバイスを示す目的でのみ使用しています。「互換」とは、検証済みかどうかにかかわらず、そのデバイス用のプロトコルがアプリに含まれているという意味です。メーカーが認証したという意味ではありません。[詳細](../trademarks.md)。

## ライセンス

GPL-3.0。独自のコードはGPL-3.0-or-later、HeadsetControl、OpenLinkHub、vaxee-autoswitch、libatk-rs、VIAから改変して取り入れた部分はGPL-3.0-onlyです。MITおよびApache-2.0のプロジェクトから改変して取り入れた部分については、元の著作権表示とライセンス表示を[THIRD_PARTY.md](../../THIRD_PARTY.md)に残しています。各ファイルにそれぞれのライセンスを明記しています。
