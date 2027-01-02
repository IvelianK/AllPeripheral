<p align="center"><img src="../images/banner.png" alt="AllPeripheral: 여러 브랜드의 키보드, 마우스, 헤드셋, 컨트롤러를 위한 하나의 로컬 앱" width="100%"></p>

<p align="center"><a href="https://www.bestpractices.dev/projects/18738"><img src="https://www.bestpractices.dev/projects/18738/badge" alt="OpenSSF Best Practices"></a></p>

<p align="center">
  <a href="https://github.com/IvelianK/AllPeripheral/releases">다운로드</a> ·
  <a href="https://iveliank.github.io/AllPeripheral/">라이브 데모</a> ·
  <a href="../devices.md">지원 장치</a> ·
  <a href="../../CONTRIBUTING.md#report-a-device">내 장치 제보하기</a> ·
  <a href="../verify.md">직접 확인하기</a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="es.md">Español</a> · <a href="zh.md">简体中文</a> · <a href="ja.md">日本語</a> · <b>한국어</b> · <a href="de.md">Deutsch</a> · <a href="fr.md">Français</a> · <a href="it.md">Italiano</a> · <a href="pt.md">Português</a> · <a href="ru.md">Русский</a>
</p>

*이 문서는 [영어 README](../../README.md)의 번역본입니다. 내용이 서로 다르면 영어판이 우선하며, [번역 수정 제안을 환영합니다](../../CONTRIBUTING.md).*

키보드, 마우스, 헤드셋의 브랜드가 제각각이면 보통 프로그램도 세 개가 필요하고, 프로그램마다 자체 서비스를 백그라운드에서 돌립니다. AllPeripheral은 이를 대신하는 무료 오픈 소스 프로그램입니다. 컴퓨터에서 실행되는 작은 서비스 하나와, 모든 장치를 설정하는 페이지 하나로 이루어져 있습니다.

**알파 버전입니다.** 지금까지 실제 하드웨어에서 테스트한 장치는 두 대이며, 모두 Windows에서 테스트했습니다. 코드 대부분은 AI 에이전트가 작성했습니다. [작업 방식은 여기에서 볼 수 있습니다](../how-ai-was-used.md).

- 계정도, 클라우드도, 텔레메트리도 없습니다. 새 버전 확인을 켠 경우(기본값은 꺼짐)나 Linux에서 fwupd로 펌웨어를 확인하는 경우에만 인터넷에 연결하며, [이를 직접 확인할 수 있습니다](../verify.md).
- Rust로 작성한 12 MB짜리 실행 파일 하나이며, 브라우저를 내장하지 않습니다. 유휴 상태에서 전용 메모리를 4 MB 사용했고, 30초 동안 프로세서 시간은 0.03초였습니다(Windows 11).
- 펌웨어는 절대 건드리지 않으며 설정, 프로필, 매크로만 기록합니다. 장치에서 값을 읽을 수 있으면 처음 변경하기 전에 원래 값을 저장해 두므로 되돌릴 수 있습니다.
- 설정은 내보낼 수 있는 파일이고, 코드는 자유 소프트웨어입니다.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="../images/keyboard-light.png">
  <img src="../images/keyboard-dark.png" alt="키보드 페이지: 키마다 작동 지점 깊이가 표시됨">
</picture>

> [!IMPORTANT]
> Windows에서 실제 하드웨어로 테스트한 장치는 Razer Huntsman V3 Pro TKL과 Logitech PRO X SUPERLIGHT 2c입니다. USB 어댑터, 카메라, Xbox Series X 이외 컨트롤러의 진동, 컨트롤러 에뮬레이션, Equalizer APO, fwupd를 통한 펌웨어 업데이트도 실제 하드웨어에서 테스트하지 않았습니다. 위의 두 장치에서도 매크로 재생, 키별 색상, 재연결, 절전 모드 해제, Synapse 또는 G HUB와의 동시 실행은 아직 테스트하지 않았습니다. 나머지 장치 지원은 다른 자유 소프트웨어 프로젝트가 공개한 작업에서 가져온 것이며, 장치를 가진 분의 테스트를 기다리고 있습니다. 앱은 이런 장치를 미검증으로 표시하고 처음 변경하기 전에 확인을 요청합니다. [사용 중인 장치가 어떻게 작동하는지 알려 주세요](../../CONTRIBUTING.md#report-a-device).

## 변경할 수 있는 항목

| | 모델에 따라 다름 |
|---|---|
| **키보드** | 조명과 키별 색상, 각 키의 기능, 작동 지점, Rapid Trigger, SOCD(Razer에서는 Snap Tap), 매크로, 온보드 프로필 |
| **마우스** | DPI와 DPI 단계, 폴링레이트, 리프트 오프 거리, 버튼, 휠, 센서, 조명, 매크로, 온보드 프로필, 배터리 |
| **헤드셋** | 이퀄라이저, 사이드톤, 마이크, 게임/채팅 믹스, 노이즈 캔슬링, 자동 전원 끄기, 조명, 배터리 |
| **유선 이어폰용 USB 어댑터** | 밴드별 이퀄라이저(밴드마다 주파수와 폭 조절), 어댑터에 저장 |
| **컨트롤러**(Xbox, PlayStation, Nintendo 및 호환 제품) | 버튼, 스틱, 드리프트 테스트, 진동, 조명, 데드존, 곡선, 트리거, 각 버튼의 동작 |
| **스트림 컨트롤러**(Elgato Stream Deck, Ajazz, Mirabox 및 유사 제품) | 각 키, 다이얼, 페달의 동작, 글자와 색상, 밝기 |
| **카메라** | 노출, 색상, 포커스, 줌, 시야각, HDR, 프로필, 격자와 히스토그램이 있는 미리보기 |

장치마다 그림이 있는 페이지가 있어 버튼, 키, 휠을 눌러 기능을 바꿀 수 있습니다. 나머지 설정은 옮기고 크기를 바꾸고 숨길 수 있는 카드에 있으며, 개요 페이지에 장치, 오디오, 장면이 모여 있습니다. 설정 검색(Ctrl+K), 변경 실행 취소, 버튼과 키 테스트를 할 수 있고, 모든 장치에 같은 조명을 적용하거나 화면이 잠기면 끌 수 있습니다. Windows에서는 컴퓨터를 쓰지 않을 때도 끌 수 있습니다. 밤에 원하는 시간 동안 끄거나 단축키로 끌 수도 있습니다.

설정할 수 있는 버튼이나 키로 단축키, 장면 또는 프로그램의 매크로를 실행할 수도 있습니다. 이 매크로는 Windows에서만 사용할 수 있으며 기본값은 꺼짐입니다. 단축키를 설정하면서 필요한 장면이나 매크로를 바로 만들 수 있습니다.

스트림 컨트롤러의 키는 단축키와 같은 일을 합니다. 프로필 변경, 장면 적용, 오디오 전환, 마이크 음소거, 조명 끄기, 설정 변경, 매크로 실행, 앱 등 열기입니다. 키에는 동작 이름이나 직접 고른 글자와 색상이 표시되며, 직접 준비한 이미지는 지원하지 않습니다. 프로필마다 모든 키가 저장되므로, 스트림 컨트롤러의 프로필을 바꾸는 키를 두면 페이지처럼 쓸 수 있습니다. 화면은 다른 조명과 함께 꺼집니다. 컴퓨터가 잠겨 있는 동안에는 키로 페이지, 밝기, 조명, 오디오 출력만 바꿀 수 있습니다. 프로그램을 종료하면 장치는 원래 화면으로 돌아갑니다. 먼저 제조사 프로그램을 종료하세요. 그러지 않으면 두 프로그램이 같은 키에 반응합니다. 잠금 상태인지 알려 주지 않는 Linux 시스템(logind 없음)에서는 항상 이 제한이 적용되어, 무언가를 열거나 매크로나 장면을 실행하거나 마이크를 음소거할 수 없습니다. 아직 어떤 제품도 실제 하드웨어에서 테스트하지 않았습니다.

일부 모델에는 키나 버튼을 누르고 있는 동안 쓰는 두 번째 기능 레이어가 있습니다. 키보드에서는 Fn, 마우스에서는 G-Shift(Logitech), Hypershift(Razer), Easy-Shift(ROCCAT)입니다. 키보드, 마우스, 헤드셋의 모델을 모르더라도 전용 페이지가 있습니다. 키로 매크로, 장면, 프로그램을 실행하거나 오디오를 전환할 수 있고, Windows에서는 마우스의 가운데 버튼과 측면 버튼으로도 할 수 있습니다. 컴퓨터가 처리하므로 장치 내부는 바뀌지 않습니다. 아는 모델을 열 수 없으면 개요 페이지에 이유가 표시됩니다. 다른 프로그램이 사용 중이거나 권한이 없는 경우입니다. 장치마다 **저장** 버튼도 있어 저장하지 못한 항목과 그 이유를 알려 줍니다.

책상 위의 다른 장치를 위한 페이지도 있으며, 사용하지 않는 페이지는 끌 수 있습니다.

- **사운드:** 각 출력 장치와 마이크의 볼륨, 밸런스, 기본 장치 설정, 스피커 테스트와 마이크 테스트. [Equalizer APO](https://sourceforge.net/projects/equalizerapo/)를 설치하면 컴퓨터 전체에 적용되는 이퀄라이저, 노이즈 감소, 음성 효과도 사용할 수 있습니다. 설치는 선택 사항입니다.
- **마이크:** 각 마이크의 볼륨, 밸런스, 기본 장치 설정, 실시간 테스트, 그리고 시스템이 제공하는 경우 증폭과 자동 게인. 헤드셋이 자체 마이크에 대해 저장하는 설정도 여기에 있습니다. Equalizer APO가 있으면 어떤 마이크에서도 음성 프리셋을 쓸 수 있습니다.
- **조명:** 모든 장치에 하나의 효과, 팔레트 또는 저장한 조명을 적용합니다.
- **컨트롤러:** 데드존, 곡선, 버튼 변경에는 에뮬레이션이 필요합니다. 에뮬레이션은 기본적으로 꺼져 있으며 직접 설치하는 드라이버를 사용합니다. [많은 게임에서 금지합니다](../anti-cheat.md). 장치 목록에 있는 모델은 이 설정을 자체적으로 저장하므로 필요하지 않습니다.
- **업데이트:** 각 장치의 현재 버전과 제조사의 공식 페이지. Linux에서는 fwupd를 통해 펌웨어를 설치할 수도 있습니다.

이 밖에도 장치별 사용자 프로필(하나씩 파일로 공유 가능), 내보내기와 가져오기, 컴퓨터 시작 시 실행, 색상, 투명도, 크기를 직접 정할 수 있는 테마 10개, 10개 언어를 지원합니다.

시계 옆의 아이콘을 누르면 각 장치의 프로필과 배터리, 시스템의 오디오 장치를 보여 주는 작은 패널이 열립니다. 아이콘에 마우스를 올리면 모든 배터리 잔량이 표시되고, 로고 대신(macOS에서는 로고 옆에) 한 장치의 잔량이나 가장 낮은 잔량을 표시할 수도 있습니다. **환경설정 > 아이콘에 배터리 표시**에서 선택하세요. 전역 단축키로 프로필을 바꾸고, 장치의 설정 하나(DPI, 밝기, 사이드톤 등)를 높이거나 낮추거나 전환하고, 기본 오디오 출력이나 입력을 전환하고(소리용, 통화용 또는 둘 다), 마이크를 음소거하고, 프로그램이나 파일, 웹페이지를 열 수 있으며, 장면은 여러 가지를 한 번에 바꿉니다. Linux와 macOS에서는 아이콘의 메뉴가 패널 역할을 합니다. 이퀄라이저에는 준비된 곡선 6개가 있고 직접 만든 곡선도 저장합니다.

<table>
  <tr>
    <td colspan="2"><img src="../images/overview-dark.png" alt="개요 페이지: 장치, 오디오, 마이크, 장면"></td>
  </tr>
  <tr>
    <td><img src="../images/mouse-dark.png" alt="DPI, 리프트 오프 거리, 폴링레이트가 있는 마우스 페이지"></td>
    <td><img src="../images/headset-dark.png" alt="이퀄라이저가 있는 헤드셋 페이지"></td>
  </tr>
  <tr>
    <td><img src="../images/controllers-dark.png" alt="버튼과 스틱 테스트가 있는 컨트롤러 페이지"></td>
    <td><img src="../images/sound-dark.png" alt="각 출력과 마이크가 있는 사운드 페이지"></td>
  </tr>
</table>

스크린샷에 나오는 장치는 예시이며, [라이브 데모](https://iveliank.github.io/AllPeripheral/)에 나오는 것과 같습니다. 데모는 브라우저에서 실행되며 실제 장치는 건드리지 않습니다. 이 헤드셋은 테스트하지 않았습니다.

## 지원 장치

**[전체 목록에서 모델 검색하기](../devices.md)**: 모델별로 변경할 수 있는 항목과 테스트 여부를 볼 수 있습니다.

300개가 넘는 브랜드의 2900개 이상 모델을 지원합니다.

| | 모델이 가장 많은 브랜드 |
|---|---|
| **마우스**(950개 이상) | ATK, Razer, Rapoo, SteelSeries, DAREU, ASUS, Corsair, VXE, VGN, Logitech, ROCCAT, Attack Shark, MCHOSE |
| **키보드**(1700개 이상) | Razer, Akko, Royal Kludge, Attack Shark, HATOR, Corsair, Epomaker, YUNZII, FL ESPORTS, CHERRY, MonsGeek, KeyCool, ASUS |
| **헤드셋 및 오디오**(200개 이상) | SteelSeries, Razer, Corsair, HyperX, Logitech, ASUS, MCHOSE, Audeze 및 FiiO, Moondrop, Tanchjim 등의 USB 어댑터 |
| **컨트롤러**(16개) | GameSir, Razer, Flydigi, 8BitDo, Logitech, BIGBIG WON, EasySMX, 소니 DualSense Edge(설정을 자체적으로 저장하는 제품) |
| **스트림 컨트롤러**(40개 이상) | Elgato, Ajazz, Mirabox, Soomfon, Mad Dog, Mars Gaming |
| **마우스 패드, 독, 거치대**(40개 이상) | Razer, SteelSeries, ASUS, Cooler Master, Corsair, ROCCAT(조명만) |

변경할 수 있는 범위는 모델마다 크게 다릅니다. 약 500개 모델에서는 조명이나 배터리 잔량만 지원하므로, 설치하기 전에 사용 중인 모델을 찾아보세요.

드라이버 두 개는 장치가 스스로 지원 기능을 알려 주기 때문에 목록 없이도 작동합니다. 하나는 Logitech HID++용이고, 다른 하나는 브랜드와 관계없이 VIA 또는 Vial 펌웨어를 쓰는 키보드용입니다. 두 번째 드라이버는 실제 하드웨어에서 테스트하지 않았습니다. 2000개가 넘는 VIA 키보드는 배열 그림이 내장되어 있고, 나머지는 정의 파일이 필요합니다. Windows 11의 동적 조명 표준(HID LampArray)을 따르는 장치의 조명도 목록 없이 작동하며, 역시 실제 하드웨어에서 테스트하지 않았습니다. 설정은 모델별로 저장됩니다. 똑같은 장치 두 대를 동시에 연결하면 한 대로 표시되고, 두 번째 장치에는 첫 번째 장치의 설정과 원래 값이 적용됩니다. 단, Stream Deck은 각각 구분합니다. 사용 중인 모델이 없으면 [지원을 요청해 주세요](https://github.com/IvelianK/AllPeripheral/issues/new?template=device.yml).

## 설치

**Windows 10 및 11.** [최신 릴리스](https://github.com/IvelianK/AllPeripheral/releases)에서 설치 프로그램을 내려받으세요. 관리자 권한을 요구하지 않습니다. 아직 서명되지 않아 Windows에서 경고가 나타날 수 있으니, 열기 전에 [파일을 확인하세요](../verify.md). 페이지를 다시 열려면 시계 옆 아이콘이나 시작 메뉴를 사용하세요. 제거하려면 **설정 > 앱**을 사용하세요.

**Linux.** [최신 릴리스](https://github.com/IvelianK/AllPeripheral/releases)에서 배포판에 맞는 `.deb`, `.rpm`, `.apk`, `.pkg.tar.zst` 중 하나를 내려받고, 그 밖의 배포판이라면 `.tar.gz`를 내려받으세요. 패키지에는 사용자에게 장치 접근 권한을 주는 udev 규칙이 들어 있으며, `.tar.gz`를 쓸 때는 직접 복사해야 합니다. VIA 또는 Vial을 쓰는 키보드에는 [별도의 규칙 한 줄](../packaging.md#keyboards-with-via-or-vial)이 필요할 수 있습니다. 규칙을 적용하면 컴퓨터에 직접 로그인해 있는 동안 내 사용자 권한으로 실행되는 모든 프로그램이 키보드를 포함해 규칙에 있는 장치와 통신할 수 있습니다. Linux에서 실제 장치로 사용해 본 사람은 아직 없습니다. [확인한 시스템과 확인 방법](../packaging.md).

**macOS 11 이상.** [최신 릴리스](https://github.com/IvelianK/AllPeripheral/releases)에서 `macos-universal.zip`을 내려받으세요. Apple Silicon과 Intel용입니다. GitHub의 Mac에서는 실행되지만, Mac에서 실제 장치로 사용해 본 사람은 아직 없습니다. Apple 인증서로 서명되지 않아 처음에는 macOS가 차단합니다. [여는 방법과 필요한 권한](../packaging.md#macos)을 확인하세요.

사용하기 전에 제조사 소프트웨어를 종료하세요. 두 프로그램이 같은 장치와 통신하면 서로 방해가 됩니다. 제조사 소프트웨어의 펌웨어 업데이트나 AllPeripheral에 없는 기능이 필요하지 않다면 제거해도 됩니다. 장치 자체 메모리에 저장된 설정은 AllPeripheral을 종료해도 유지되지만, 나머지는 AllPeripheral이 실행 중이어야 합니다.

## 작동 방식

```mermaid
flowchart LR
  P["브라우저의 페이지"] <-->|"127.0.0.1, 액세스 키 사용"| S["AllPeripheral 서비스"]
  S <-->|HID| K["키보드"]
  S <-->|HID| M["마우스"]
  S <-->|HID| H["헤드셋"]
  S --- F[("파일에 저장된 설정")]
```

1. USB 식별자로 장치를 인식합니다. Logitech HID++와 VIA처럼 지원하는 기능을 스스로 알려 주는 장치도 있고, 나머지는 모델별 표를 사용합니다.
2. 변경할 때마다 값을 검사한 뒤 전송하고, 장치가 허용하면 다시 읽어 확인합니다. 읽을 수 없는 항목은 따로 표시합니다. 변경을 받기만 하는 헤드셋이 많습니다.
3. 장치를 연결하거나, 로그인하거나, 컴퓨터가 절전 모드에서 깨어날 때 설정을 다시 적용하도록 만들어졌습니다. 재연결과 절전 모드 해제는 아직 실제 장치에서 테스트하지 않았습니다.

드라이버를 설치하거나 다른 프로세스를 들여다보지 않습니다. 컨트롤러는 XInput, evdev 또는 HID로 읽고, 카메라는 시스템의 조절 기능을 통해 다룹니다. 시계 옆에 아이콘이 남아 있으므로 페이지는 언제든 닫아도 됩니다.

터미널에서 `--background`를 쓰면 브라우저를 열지 않고 시작하며, `--quit`를 쓰면 실행 중인 AllPeripheral을 종료합니다.

`allperipheral --restore [파일]`은 설정의 마지막 사본 또는 지정한 파일로 시작합니다. 반복하면 마지막 두 사본이 번갈아 적용됩니다. 사본은 `config.json` 옆에 있으며 버전이 바뀔 때 자동으로 만들어집니다. 다른 사람에게 받은 파일에는 사용하지 마세요. 그런 파일은 환경설정에서 가져오세요. 가져오기 전에 어떤 내용이 있는지 먼저 보여 줍니다.

`--scene "이름"`은 실행 중인 AllPeripheral에서 장면을 적용합니다. 바탕 화면 바로 가기, Stream Deck 또는 예약된 작업에서 쓸 수 있습니다. 장면 페이지에는 전체 명령을 복사하는 버튼이 있으며, PowerShell에서는 앞에 `&`를 붙이세요. 장면이 적용될 때까지 기다린 뒤, 모두 잘되면 0, 실패한 것이 있으면 1, AllPeripheral이 실행 중이 아니면 2, 그 이름의 장면이 없으면 3, 2분 30초가 지나도 끝나지 않으면 4로 종료합니다.

`--set 장치 설정 변경`은 실행 중인 AllPeripheral에서 설정 하나를 바꾸고 현재 값을 출력합니다. 종료 번호는 위와 같으며, 장치나 설정, 변경이 올바르지 않으면 3입니다. 장치는 `--status`에 나오는 식별자나 이름으로 지정하고, 해당 설정이 없으면 사용할 수 있는 설정의 목록을 보여 줍니다. 변경에는 다음을 쓸 수 있습니다.

| 변경 | 동작 |
|---|---|
| `800`, `on`, `off` 또는 옵션 | 그 값으로 설정합니다 |
| `+100` 또는 `-100` | 한계까지 값을 높이거나 낮춥니다 |
| `800 1600 3200` | 실행할 때마다 목록의 다음 값으로 바꿉니다 |
| `next` 또는 `previous` | 다음 또는 이전 옵션으로 바꿉니다 |
| `=-3` | 음수 값으로 설정합니다 |

예: `allperipheral --set "Razer Huntsman V3 Pro TKL" brightness +10`. 단축키 페이지에서 설정을 바꾸는 단축키의 전체 명령을 복사할 수 있습니다. 아무도 테스트하지 않은 모델은 해당 장치 페이지에서 안내에 동의한 뒤에만 여기에서 바꿀 수 있습니다.

`--status`는 장치 목록을 배터리 잔량, 충전 여부, 프로필과 함께 JSON으로 출력합니다. 상태 표시줄이나 스크립트에서 쓸 수 있습니다. 성공하면 0, AllPeripheral이 실행 중이 아니면 2, 실패한 것이 있으면 1로 종료합니다. Windows에서는 `allperipheral --status | ConvertFrom-Json`처럼 출력을 다른 프로그램이나 파일로 보내세요.

## 게임과 안티치트

AllPeripheral은 게임을 읽거나 코드를 주입하지 않지만, 안티치트가 어떻게 반응할지는 어떤 프로그램도 보장할 수 없습니다. Snap Tap과 매크로는 장치 자체에서 실행되더라도 게임 규정에 어긋날 수 있습니다. [게임을 하기 전에 읽어 보세요](../anti-cheat.md).

## 보안과 개인정보 보호

- 취약점을 비공개로 제보하기: [SECURITY.md](../../SECURITY.md).
- 저장되는 정보와 저장 위치: [PRIVACY.md](../../PRIVACY.md). 매크로는 암호화되지 않은 상태로 저장되므로 비밀번호는 녹화하지 마세요.
- 내려받은 파일을 검증하고 컴퓨터에서 아무것도 전송되지 않음을 확인하는 방법: [docs/verify.md](../verify.md).

프로토콜은 공식적인 것이 아닙니다. 잘못된 명령 때문에 장치 설정이 잘못되거나, 최악의 경우 장치를 쓸 수 없게 될 수 있으며, 장치의 보증 조건이 문제가 될 수도 있습니다. AllPeripheral은 [라이선스](../../LICENSE) 제15조부터 제17조까지의 설명과 같이 법이 허용하는 범위에서 보증 없이 제공됩니다. 이는 법이 보장하는 사용자의 권리를 제한하지 않습니다.

## 다른 프로젝트와 비교

각 분야에서 더 성숙한 프로젝트들이 있으며, 그쪽이 더 잘 맞을 수도 있습니다.

| 원하는 것 | 살펴볼 프로젝트 |
|---|---|
| 효과와 플러그인을 갖춘 컴퓨터 전체 조명 제어 | [OpenRGB](https://openrgb.org) |
| Linux에서 전용 드라이버로 Razer 장치 사용 | [OpenRazer](https://openrazer.github.io)와 [Polychromatic](https://polychromatic.app) |
| Linux에서 Logitech 장치 사용, 수신기 페어링과 규칙 포함 | [Solaar](https://pwr-solaar.github.io/Solaar/) |
| Linux에서 배포판 패키지로 설치해 게이밍 마우스 설정 | [Piper](https://github.com/libratbag/piper) |
| 명령줄이나 스크립트로 헤드셋 제어 | [HeadsetControl](https://github.com/Sapd/HeadsetControl) |
| 아무것도 설치하지 않고 웹페이지에서 마우스와 키보드 설정 | [OpenMouse](https://github.com/OpenMouse-Project/openmouse) |

AllPeripheral은 계정도 클라우드도 없는 프로그램 하나로 키보드, 마우스, 헤드셋, 컨트롤러를 모두 다루고 싶은 분을 위한 것입니다.

## AI를 사용한 방식

코드 대부분은 메인테이너의 지휘 아래 AI 에이전트가 작성했습니다. 에이전트에는 프로토콜을 단 한 바이트도 기억에 의존해 쓰지 말라고 지시합니다. 이는 규칙일 뿐 증명은 아니므로, 직접 대조해 볼 수 있도록 드라이버마다 출처를 밝힙니다. 모든 변경은 같은 테스트를 통과하고, 별도의 에이전트가 작업물이 틀렸음을 입증하려고 시도하며, 실제 장치로 확인한 것만 테스트한 것으로 인정합니다. 장치 지원의 대부분은 아주 짧은 기간에 작성되었고, 독립적인 제3자가 검토한 적은 없습니다. [전체 방식과 그 한계](../how-ai-was-used.md).

## 빌드와 기여

```sh
cargo test
cargo build --release --locked
```

[rustup](https://rustup.rs)에서 설치할 수 있는 Rust 1.89 이상과 C 컴파일러가 필요합니다. 장치 테스트, 번역, 버그 수정 모두 환영합니다. [CONTRIBUTING.md](../../CONTRIBUTING.md)부터 읽어 보세요.

## 감사의 말

이 프로젝트는 다른 이들이 알아낸 것을 공개해 준 덕분에 존재합니다: [OpenRazer](https://github.com/openrazer/openrazer), [OpenRGB](https://github.com/CalcProgrammer1/OpenRGB), [Solaar](https://github.com/pwr-Solaar/Solaar), [libratbag](https://github.com/libratbag/libratbag), [HeadsetControl](https://github.com/Sapd/HeadsetControl), [EasyRazer](https://github.com/janeblower/easyrazer), [QMK](https://github.com/qmk/qmk_firmware), [Hubless](https://github.com/Ynnad242/hubless) 그리고 [더 많은 프로젝트](../../THIRD_PARTY.md). 아이디어는 [OpenMouse](https://github.com/OpenMouse-Project/openmouse)에서 영감을 받았습니다.

## 상표

AllPeripheral은 독립 프로젝트이며, 어떤 제조사와도 제휴 관계가 없고 후원이나 승인을 받지 않았습니다. 브랜드, 제품, 기능의 이름은 각 소유자의 것이며, 어떤 장치와 호환되는지 알리는 용도로만 사용합니다. "호환"은 테스트 여부와 관계없이 앱에 해당 장치용 프로토콜이 들어 있다는 뜻이며, 제조사가 인증했다는 뜻이 아닙니다. [자세한 내용](../trademarks.md).

## 라이선스

GPL-3.0. 자체 코드는 GPL-3.0-or-later이고, HeadsetControl, OpenLinkHub, VIA 및 THIRD_PARTY.md에 GPL-3.0-only로 표시된 다른 프로젝트에서 가져와 수정한 코드는 GPL-3.0-only입니다. MIT 및 Apache-2.0 프로젝트에서 가져와 수정한 부분은 해당 고지를 [THIRD_PARTY.md](../../THIRD_PARTY.md)에 그대로 유지합니다. 각 파일에 해당 라이선스가 명시되어 있습니다.
