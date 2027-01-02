<p align="center"><img src="../images/banner.png" alt="AllPeripheral: eine lokale App für Tastaturen, Mäuse, Headsets und Controller verschiedener Marken" width="100%"></p>

<p align="center"><a href="https://www.bestpractices.dev/projects/18738"><img src="https://www.bestpractices.dev/projects/18738/badge" alt="OpenSSF Best Practices"></a></p>

<p align="center">
  <a href="https://github.com/IvelianK/AllPeripheral/releases">Download</a> ·
  <a href="https://iveliank.github.io/AllPeripheral/">Live-Demo</a> ·
  <a href="../devices.md">Unterstützte Geräte</a> ·
  <a href="../../CONTRIBUTING.md#report-a-device">Gerät melden</a> ·
  <a href="../verify.md">Selbst nachprüfen</a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="es.md">Español</a> · <a href="zh.md">简体中文</a> · <a href="ja.md">日本語</a> · <a href="ko.md">한국어</a> · <b>Deutsch</b> · <a href="fr.md">Français</a> · <a href="it.md">Italiano</a> · <a href="pt.md">Português</a> · <a href="ru.md">Русский</a>
</p>

*Dies ist eine Übersetzung der englischen README. Bei Abweichungen gilt das Original; [Korrekturen sind willkommen](../../CONTRIBUTING.md).*

Eine Tastatur von der einen Marke, eine Maus von der anderen und ein Headset von einer dritten: Das bedeutet meist drei Programme, jedes mit eigenen Diensten im Hintergrund. AllPeripheral ist eine kostenlose Open-Source-Alternative: ein kleiner Dienst auf deinem Computer mit einer Seite, auf der du alle Geräte einstellst.

**Alpha-Version:** Bisher wurden zwei Geräte auf echter Hardware getestet, beide unter Windows. Der Großteil des Codes stammt von KI-Agenten, und [so lief das ab](../how-ai-was-used.md).

- Kein Konto, keine Cloud, keine Telemetrie. AllPeripheral geht nur online, wenn du es nach neuen Versionen suchen lässt (standardmäßig aus) oder unter Linux mit fwupd nach Firmware, und [das kannst du nachprüfen](../verify.md).
- Eine einzige, 12 MB große Programmdatei, in Rust geschrieben und ohne eingebauten Browser. Im Leerlauf belegte sie 3 MB privaten Speicher, und in 30 Sekunden verbrauchte sie 0,03 Sekunden Prozessorzeit (Windows 11).
- Es schreibt nie Firmware, nur Einstellungen, Profile und Makros. Vor der ersten Änderung sichert es den ursprünglichen Wert, sofern er sich aus dem Gerät auslesen lässt, damit du zurück kannst.
- Deine Einstellungen liegen in einer Datei, die du exportieren kannst, und der Code ist freie Software.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="../images/keyboard-light.png">
  <img src="../images/keyboard-dark.png" alt="Tastaturseite: Jede Taste zeigt ihre Auslösetiefe">
</picture>

> [!IMPORTANT]
> Auf echter Hardware unter Windows getestet: Razer Huntsman V3 Pro TKL und Logitech PRO X SUPERLIGHT 2c. Ebenfalls nicht auf echter Hardware getestet: USB-Adapter, Kameras, die Vibration anderer Controller als dem der Xbox Series X, die Emulation von Controllern, Equalizer APO und Firmware über fwupd. Auf diesen beiden noch nicht getestet: das Abspielen von Makros, die Farbe einzelner Tasten, das erneute Verbinden, das Aufwachen aus dem Energiesparmodus und der Betrieb neben Synapse oder G HUB. Die übrigen Geräte beruhen auf der öffentlichen Arbeit anderer freier Projekte und warten auf jemanden, der sie besitzt. Die App kennzeichnet sie als ungetestet und fragt vor der ersten Änderung nach. [Sag uns, wie deines funktioniert](../../CONTRIBUTING.md#report-a-device).

## Was du einstellen kannst

| | Je nach Modell |
|---|---|
| **Tastaturen** | Beleuchtung und Farbe jeder Taste, Belegung jeder Taste, Auslösepunkt, Rapid Trigger, SOCD (bei Razer Snap Tap), Makros, Onboard-Profile |
| **Mäuse** | DPI und DPI-Stufen, Abfragerate, Lift-off-Distanz, Tasten, Rad, Sensor, Beleuchtung, Makros, Onboard-Profile, Akku |
| **Headsets** | Equalizer, Mithörton, Mikrofon, Spiel/Chat-Mix, Geräuschunterdrückung, automatisches Ausschalten, Beleuchtung, Akku |
| **USB-Adapter für kabelgebundene Kopfhörer** | Equalizer mit Bändern, mit Frequenz und Breite jedes Bandes, im Adapter gespeichert |
| **Controller** (Xbox, PlayStation, Nintendo und kompatible) | Test von Tasten, Sticks und Drift, Vibration, Beleuchtung, Totzonen, Kurven, Trigger, Belegung jeder Taste |
| **Stream-Controller** (Elgato Stream Deck, Ajazz, Mirabox und ähnliche) | Belegung jeder Taste, jedes Drehreglers und Pedals, Text und Farbe, Helligkeit |
| **Kameras** | Belichtung, Farbe, Fokus, Zoom, Sichtfeld und HDR, Profile, Vorschau mit Hilfsraster und Histogramm |

Jedes Gerät hat eine eigene Seite mit einer Zeichnung: Klicke auf eine Maustaste, eine Taste oder das Rad, um die Funktion zu ändern. Die übrigen Einstellungen liegen auf Karten, die du verschieben, in der Größe ändern und ausblenden kannst, und eine Übersicht zeigt Geräte, Ton und Szenen zusammen. Du kannst jede Einstellung suchen (Strg+K), Änderungen rückgängig machen, Tasten testen und auf allen Geräten dasselbe Licht einstellen oder es bei gesperrtem Bildschirm und, unter Windows, bei Nichtbenutzung des Computers ausschalten. Du kannst die Lichter auch nachts, zwischen den Uhrzeiten deiner Wahl, oder mit einem Tastenkürzel ausschalten.

Eine konfigurierbare Taste kann auch ein Tastenkürzel, eine Szene oder ein Makro des Programms auslösen. Diese Makros gibt es nur unter Windows, und sie sind standardmäßig aus. Beim Einrichten eines Tastenkürzels kannst du die Szene oder das Makro dafür gleich anlegen.

Die Tasten eines Stream-Controllers können dasselbe wie ein Tastenkürzel: das Profil wechseln, eine Szene anwenden, das Audiogerät wechseln, das Mikrofon stummschalten, die Lichter ausschalten, eine Einstellung ändern, ein Makro starten oder etwas öffnen. Das Programm zeichnet den Namen der jeweiligen Funktion oder den Text und die Farbe deiner Wahl; eigene Bilder werden nicht unterstützt. Jedes Profil speichert alle Tasten, sodass du mit einer Taste, die das Profil des Stream-Controllers wechselt, mehrere Seiten hast. Die Bildschirme gehen mit den anderen Lichtern aus. Bei gesperrtem Computer ändern die Tasten nur die Seite, die Helligkeit, die Beleuchtung und die Audioausgabe. Wenn das Programm beendet wird, zeigt das Gerät wieder seinen eigenen Bildschirm. Schließe vorher das Programm des Herstellers: Beide würden auf dieselben Tasten reagieren. Auf einem Linux-System, das nicht mitteilt, ob es gesperrt ist (ohne logind), gilt diese Einschränkung immer: Die Tasten öffnen nichts, starten keine Makros oder Szenen und schalten das Mikrofon nicht stumm. Bisher wurde keines davon auf echter Hardware getestet.

Manche Modelle haben eine zweite Ebene von Funktionen, die gilt, solange eine Taste gehalten wird: Fn bei Tastaturen und G-Shift (Logitech), Hypershift (Razer) oder Easy-Shift (ROCCAT) bei Mäusen. Ist das Modell einer Tastatur, einer Maus oder eines Headsets nicht bekannt, hat es trotzdem eine eigene Seite: Die Tasten können Makros, Szenen, Programme und Audiowechsel starten, unter Windows auch die mittlere und die seitlichen Maustasten. Das übernimmt der Computer, im Gerät selbst ändert sich nichts. Lässt sich ein bekanntes Gerät nicht öffnen, nennt die Übersicht den Grund: Ein anderes Programm verwendet es oder die Berechtigung fehlt. Jedes Gerät hat außerdem eine Schaltfläche zum **Speichern**, die zeigt, was nicht gespeichert werden konnte und warum.

Auch für den Rest des Schreibtischs gibt es Seiten, und die, die du nicht brauchst, kannst du ausschalten:

- **Ton:** Lautstärke, Balance und Standardgerät für jeden Ausgang und jedes Mikrofon, ein Lautsprechertest und ein Mikrofontest. Wenn du [Equalizer APO](https://sourceforge.net/projects/equalizerapo/) installierst, auch ein Equalizer für den ganzen Computer, Rauschreduzierung und Stimmeffekte. Das ist optional.
- **Mikrofone:** Lautstärke, Balance und Standardgerät für jedes Mikrofon, ein Live-Test sowie Verstärkung und automatische Aussteuerung, wenn das System sie anbietet. Auch was ein Headset zu seinem eigenen Mikrofon speichert, findest du hier. Mit Equalizer APO gibt es für jedes Mikrofon Voreinstellungen für die Stimme.
- **Beleuchtung:** ein Effekt, eine Palette oder eine gespeicherte Beleuchtung für alle deine Geräte.
- **Controller:** Totzonen, Kurven und geänderte Tasten brauchen die Emulation, die standardmäßig aus ist und Treiber verwendet, die du selbst installierst. [Viele Spiele verbieten sie](../anti-cheat.md). Die Modelle in der Geräteliste speichern sie selbst und brauchen sie nicht.
- **Aktualisierungen:** die Version jedes Geräts und die offizielle Seite seines Herstellers. Unter Linux lässt sich über fwupd auch Firmware installieren.

Außerdem: eigene Profile für jedes Gerät, die du einzeln als Datei weitergeben kannst, Export und Import, Start mit dem Computer, zehn Designs mit eigenen Farben, Transparenz und Größen und zehn Sprachen.

Das Symbol neben der Uhr öffnet ein kleines Fenster mit Profil und Akkustand jedes Geräts und den Audiogeräten des Systems. Zeigst du mit der Maus darauf, siehst du alle Akkustände, und statt des Logos (unter macOS daneben) kann es den Akkustand eines Geräts oder den niedrigsten anzeigen: Das wählst du unter **App-Einstellungen > Akku im Symbol**. Globale Tastenkürzel wechseln Profile, erhöhen, verringern oder schalten eine Einstellung eines Geräts um (DPI, Helligkeit, Mithörton), wechseln die Standard-Audioausgabe oder -eingabe (für Ton, für Anrufe oder für beides), schalten das Mikrofon stumm und öffnen ein Programm, eine Datei oder eine Webseite; eine Szene ändert mehrere Dinge auf einmal. Unter Linux und macOS ist das Fenster das Menü des Symbols. Der Equalizer hat sechs fertige Kurven und speichert deine eigenen.

<table>
  <tr>
    <td colspan="2"><img src="../images/overview-dark.png" alt="Übersichtsseite: Geräte, Audio, Mikrofon und Szenen"></td>
  </tr>
  <tr>
    <td><img src="../images/mouse-dark.png" alt="Mausseite mit DPI, Lift-off-Distanz und Abfragerate"></td>
    <td><img src="../images/headset-dark.png" alt="Headset-Seite mit dem Equalizer"></td>
  </tr>
  <tr>
    <td><img src="../images/controllers-dark.png" alt="Controller-Seite mit dem Test von Tasten und Sticks"></td>
    <td><img src="../images/sound-dark.png" alt="Ton-Seite mit allen Ausgängen und Mikrofonen"></td>
  </tr>
</table>

Die Screenshots zeigen Beispielgeräte, dieselben wie in der [Live-Demo](https://iveliank.github.io/AllPeripheral/), die in deinem Browser läuft, ohne auf deine Geräte zuzugreifen. Das Headset wurde nicht getestet.

## Unterstützte Geräte

**[Such dein Modell in der vollständigen Liste](../devices.md)**. Dort steht für jedes Gerät, was sich ändern lässt und ob es getestet wurde.

Mehr als 2900 Modelle von über 300 Marken:

| | Marken mit den meisten Modellen |
|---|---|
| **Mäuse** (über 950) | ATK, Razer, Rapoo, SteelSeries, DAREU, ASUS, Corsair, VXE, VGN, Logitech, ROCCAT, Attack Shark, MCHOSE |
| **Tastaturen** (über 1700) | Razer, Akko, Royal Kludge, Attack Shark, HATOR, Corsair, Epomaker, YUNZII, FL ESPORTS, CHERRY, MonsGeek, KeyCool, ASUS |
| **Headsets und Audio** (über 200) | SteelSeries, Razer, Corsair, HyperX, Logitech, ASUS, MCHOSE, Audeze und USB-Adapter von FiiO, Moondrop, Tanchjim und anderen |
| **Controller** (16) | GameSir, Razer, Flydigi, 8BitDo, Logitech, BIGBIG WON, EasySMX und der DualSense Edge von Sony, die ihre Einstellungen selbst speichern |
| **Stream-Controller** (über 40) | Elgato, Ajazz, Mirabox, Soomfon, Mad Dog, Mars Gaming |
| **Mauspads, Docks und Ständer** (über 40) | Razer, SteelSeries, ASUS, Cooler Master, Corsair, ROCCAT: nur ihre Beleuchtung |

Wie viel du einstellen kannst, ist sehr unterschiedlich. Bei etwa 500 Modellen ist es nur die Beleuchtung oder der Akkustand: Sieh vor der Installation nach, was bei deinem geht.

Zwei Treiber kommen ohne Liste aus, weil das Gerät selbst mitteilt, was es kann: Logitech HID++ und Tastaturen jeder Marke mit VIA- oder Vial-Firmware. Der zweite wurde nicht auf echter Hardware getestet. Für über 2000 VIA-Tastaturen ist die Zeichnung schon enthalten, die übrigen brauchen eine Definitionsdatei. Auch die Beleuchtung von Geräten, die dem Standard der dynamischen Beleuchtung von Windows 11 folgen (HID LampArray), funktioniert ohne Liste und wurde ebenfalls nicht auf echter Hardware getestet. Einstellungen werden je Modell gespeichert: Zwei gleiche Geräte, die gleichzeitig angeschlossen sind, erscheinen als eines, und ein zweites Exemplar erhält die Einstellungen und die Originalwerte des ersten. Stream Decks werden dagegen voneinander unterschieden. Fehlt deines, [frag danach](https://github.com/IvelianK/AllPeripheral/issues/new?template=device.yml).

## Installation

**Windows 10 und 11.** Lade das Installationsprogramm aus dem [neuesten Release](https://github.com/IvelianK/AllPeripheral/releases) herunter. Es verlangt keine Administratorrechte. Es ist noch nicht signiert, deshalb zeigt Windows möglicherweise eine Warnung an: [Prüfe die Datei](../verify.md), bevor du sie öffnest. Die Seite öffnest du später wieder über das Symbol neben der Uhr oder über das Startmenü. Deinstallieren kannst du es unter **Einstellungen > Apps**.

**Linux.** Lade aus dem [neuesten Release](https://github.com/IvelianK/AllPeripheral/releases) das `.deb`, `.rpm`, `.apk` oder `.pkg.tar.zst` für deine Distribution herunter, für alle anderen das `.tar.gz`. Die Pakete enthalten die udev-Regeln, die deinem Benutzer Zugriff auf die Geräte geben; beim `.tar.gz` kopierst du sie selbst. Tastaturen mit VIA oder Vial brauchen unter Umständen [eine eigene Zeile](../packaging.md#keyboards-with-via-or-vial). Solange du direkt am Computer angemeldet bist, kann dann jedes Programm, das unter deinem Benutzer läuft, mit den Geräten in diesen Regeln kommunizieren, auch mit Tastaturen. Unter Linux hat es noch niemand mit einem echten Gerät ausprobiert. [Welche Systeme geprüft wurden und wie](../packaging.md).

**macOS 11 oder neuer.** Lade `macos-universal.zip` von der [neuesten Version](https://github.com/IvelianK/AllPeripheral/releases) herunter, für Apple-Chips und Intel. Es startet auf den Macs von GitHub, aber niemand hat es bisher mit einem echten Gerät an einem Mac ausprobiert. Es ist nicht mit einem Apple-Zertifikat signiert, deshalb blockiert macOS es beim ersten Mal: [so öffnest du es, und welche Berechtigung es braucht](../packaging.md#macos).

Schließe vor der Nutzung die Software des Herstellers: Zwei Programme, die mit demselben Gerät kommunizieren, kommen sich in die Quere. Die Herstellersoftware kannst du deinstallieren, wenn du weder ihre Firmware-Updates noch die Funktionen brauchst, die hier fehlen. Was ein Gerät im eigenen Speicher ablegt, bleibt erhalten, wenn du AllPeripheral beendest; für alles andere muss es laufen.

## So funktioniert es

```mermaid
flowchart LR
  P["Seite in deinem Browser"] <-->|"127.0.0.1, mit Schlüssel"| S["AllPeripheral-Dienst"]
  S <-->|HID| K["Tastatur"]
  S <-->|HID| M["Maus"]
  S <-->|HID| H["Headset"]
  S --- F[("Deine Einstellungen, in einer Datei")]
```

1. AllPeripheral erkennt deine Geräte an ihrer USB-Kennung. Manche, etwa solche mit Logitech HID++ oder VIA, teilen mit, was sie unterstützen; für die übrigen gibt es eine Tabelle je Modell.
2. Jede Änderung wird geprüft, gesendet und, wenn das Gerät es zulässt, zur Bestätigung wieder ausgelesen. Was sich nicht auslesen lässt, ist gekennzeichnet: Viele Headsets nehmen Änderungen nur entgegen.
3. Es ist dafür gebaut, deine Einstellungen erneut anzuwenden, wenn du das Gerät verbindest, dich anmeldest oder den Computer aufweckst. Das erneute Verbinden und das Aufwachen wurden noch nicht mit echten Geräten getestet.

Es installiert keine Treiber und sieht sich keine anderen Prozesse an. Controller werden mit XInput, evdev oder HID ausgelesen, Kameras über die Regler des Systems. Es bleibt ein Symbol neben der Uhr; die Seite kannst du jederzeit schließen.

Im Terminal startet `--background` das Programm, ohne den Browser zu öffnen, und `--quit` beendet die laufende Instanz.

`allperipheral --restore [Datei]` startet mit der letzten Kopie deiner Einstellungen oder mit dieser Datei. Wiederholst du es, wechselt es zwischen den beiden letzten. Die Kopien liegen neben `config.json` und entstehen bei jedem Versionswechsel von selbst. Nimm dafür keine Datei von jemand anderem: Importiere sie in den App-Einstellungen, die zuerst zeigen, was sie enthält.

`--scene "Name"` wendet eine Szene in der laufenden Instanz an, etwa für eine Desktopverknüpfung, ein Stream Deck oder eine geplante Aufgabe. Auf der Seite der Szenen kopiert eine Schaltfläche den ganzen Befehl; in PowerShell schreibst du `&` davor. Der Befehl wartet, bis die Szene angewendet ist, und endet mit 0, wenn alles geklappt hat, 1, wenn etwas fehlgeschlagen ist, 2, wenn AllPeripheral nicht läuft, 3, wenn es keine Szene mit diesem Namen gibt, und 4, wenn es nach zweieinhalb Minuten noch daran arbeitet.

`--set GERÄT EINSTELLUNG ÄNDERUNG` ändert eine Einstellung in der laufenden Instanz, gibt den jetzigen Wert aus und endet mit denselben Zahlen, mit 3, wenn das Gerät, die Einstellung oder die Änderung keinen Sinn ergibt. Das Gerät ist seine Kennung in `--status` oder sein Name, und wenn es die Einstellung nicht gibt, werden die vorhandenen aufgelistet. Die Änderung kann sein:

| Änderung | Was sie bewirkt |
|---|---|
| `800`, `on`, `off` oder eine Option | Stellt diesen Wert ein |
| `+100` oder `-100` | Erhöht oder verringert ihn, bis zu seiner Grenze |
| `800 1600 3200` | Bei jedem Aufruf der nächste aus der Liste |
| `next` oder `previous` | Die nächste oder die vorherige Option |
| `=-3` | Stellt einen negativen Wert ein |

Zum Beispiel `allperipheral --set "Razer Huntsman V3 Pro TKL" brightness +10`. Die Seite der Tastenkürzel kopiert den ganzen Befehl für diejenigen, die eine Einstellung ändern. Ein Modell, das niemand getestet hat, lässt sich von hier aus erst ändern, wenn du den Hinweis auf seiner Seite bestätigt hast.

`--status` gibt deine Geräte als JSON aus, mit Akkustand, Ladezustand und Profil, für eine Statusleiste oder ein Skript. Der Befehl endet mit 0, mit 2, wenn AllPeripheral nicht läuft, und mit 1, wenn etwas fehlgeschlagen ist. Unter Windows leitest du die Ausgabe an ein anderes Programm oder in eine Datei, zum Beispiel `allperipheral --status | ConvertFrom-Json`.

## Spiele und Anti-Cheat

AllPeripheral liest keine Spiele aus und schleust keinen Code ein, aber kein Programm kann garantieren, wie ein Anti-Cheat reagiert. Snap Tap und Makros können gegen die Regeln eines Spiels verstoßen, selbst wenn das Gerät sie selbst ausführt. [Lies das, bevor du spielst](../anti-cheat.md).

## Sicherheit und Datenschutz

- Sicherheitslücken vertraulich melden: [SECURITY.md](../../SECURITY.md).
- Was wo gespeichert wird: [PRIVACY.md](../../PRIVACY.md). Makros werden unverschlüsselt gespeichert, zeichne also keine Passwörter auf.
- Wie du einen Download überprüfst und dass nichts deinen Computer verlässt: [docs/verify.md](../verify.md).

Die Protokolle sind nicht offiziell. Ein falscher Befehl könnte ein Gerät falsch konfiguriert oder im schlimmsten Fall unbrauchbar zurücklassen, und auch die Garantiebedingungen deines Geräts können eine Rolle spielen. AllPeripheral wird ohne Gewährleistung angeboten, soweit gesetzlich zulässig, wie in den Abschnitten 15 bis 17 der [Lizenz](../../LICENSE) erläutert. Deine gesetzlichen Rechte werden dadurch nicht eingeschränkt.

## Vergleich mit anderen Projekten

Andere sind auf ihrem Gebiet ausgereifter und passen vielleicht besser zu dir:

| Wenn du das suchst | Sieh dir das an |
|---|---|
| Beleuchtung für den ganzen Computer, mit Effekten und Plugins | [OpenRGB](https://openrgb.org) |
| Razer unter Linux, mit eigenen Treibern | [OpenRazer](https://openrazer.github.io) mit [Polychromatic](https://polychromatic.app) |
| Logitech unter Linux, mit Empfängerkopplung und Regeln | [Solaar](https://pwr-solaar.github.io/Solaar/) |
| Gaming-Mäuse unter Linux, aus den Paketen deiner Distribution | [Piper](https://github.com/libratbag/piper) |
| Headsets über die Kommandozeile oder ein Skript | [HeadsetControl](https://github.com/Sapd/HeadsetControl) |
| Mäuse und Tastaturen über eine Webseite, ganz ohne Installation | [OpenMouse](https://github.com/OpenMouse-Project/openmouse) |

AllPeripheral ist für alle, die Tastatur, Maus, Headset und Controller in einem Programm haben wollen, ohne Konto und ohne Cloud.

## Wie KI eingesetzt wurde

KI-Agenten haben den Großteil des Codes geschrieben, angeleitet vom Maintainer: Die Agenten sind angewiesen, nie ein Byte eines Protokolls aus dem Gedächtnis zu schreiben. Das ist eine Regel und kein Beweis, deshalb nennt jeder Treiber seine Quelle, damit du vergleichen kannst. Jede Änderung durchläuft dieselben Tests, separate Agenten versuchen, Fehler in der Arbeit nachzuweisen, und nur ein echtes Gerät zählt als getestet. Der Großteil der Geräteunterstützung entstand in sehr kurzer Zeit, und keine unabhängige Person hat sie überprüft. [Die vollständige Methode und ihre Grenzen](../how-ai-was-used.md).

## Bauen und mitmachen

```sh
cargo test
cargo build --release --locked
```

Du brauchst Rust 1.89 oder neuer, von [rustup](https://rustup.rs), und einen C-Compiler. Geräte testen, übersetzen oder Fehler beheben, alles ist willkommen: Fang mit [CONTRIBUTING.md](../../CONTRIBUTING.md) an.

## Danksagung

Dieses Projekt gibt es, weil andere veröffentlicht haben, was sie herausgefunden haben: [OpenRazer](https://github.com/openrazer/openrazer), [OpenRGB](https://github.com/CalcProgrammer1/OpenRGB), [Solaar](https://github.com/pwr-Solaar/Solaar), [libratbag](https://github.com/libratbag/libratbag), [HeadsetControl](https://github.com/Sapd/HeadsetControl), [EasyRazer](https://github.com/janeblower/easyrazer), [QMK](https://github.com/qmk/qmk_firmware), [Hubless](https://github.com/Ynnad242/hubless) und [viele mehr](../../THIRD_PARTY.md). Die Idee wurde von [OpenMouse](https://github.com/OpenMouse-Project/openmouse) inspiriert.

## Marken

AllPeripheral ist ein unabhängiges Projekt, das mit keinem Hersteller verbunden ist und von keinem gesponsert oder gebilligt wird. Die Namen von Marken, Produkten und Funktionen gehören ihren Inhabern und dienen nur der Angabe, mit welchen Geräten es kompatibel ist. „Kompatibel“ bedeutet, dass die App ein Protokoll für das Gerät enthält, ob getestet oder nicht. Es bedeutet nicht, dass der Hersteller es zertifiziert hat. [Weitere Einzelheiten](../trademarks.md).

## Lizenz

GPL-3.0. Unser eigener Code steht unter GPL-3.0-or-later; was aus HeadsetControl, OpenLinkHub, VIA und den übrigen in THIRD_PARTY.md so gekennzeichneten Projekten übernommen und angepasst wurde, unter GPL-3.0-only. Für Teile, die aus Projekten unter MIT und Apache-2.0 angepasst wurden, stehen deren Hinweise weiterhin in [THIRD_PARTY.md](../../THIRD_PARTY.md). Jede Datei gibt ihre eigene Lizenz an.
