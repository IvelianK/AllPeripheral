<p align="center"><img src="../images/banner.png" alt="AllPeripheral: un'unica app locale per tastiere, mouse, cuffie e controller di marche diverse" width="100%"></p>

<p align="center"><a href="https://www.bestpractices.dev/projects/18738"><img src="https://www.bestpractices.dev/projects/18738/badge" alt="OpenSSF Best Practices"></a></p>

<p align="center">
  <a href="https://github.com/IvelianK/AllPeripheral/releases">Scarica</a> ·
  <a href="https://iveliank.github.io/AllPeripheral/">Demo online</a> ·
  <a href="../devices.md">Dispositivi supportati</a> ·
  <a href="../../CONTRIBUTING.md#report-a-device">Segnala il tuo dispositivo</a> ·
  <a href="../verify.md">Verifica di persona</a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="es.md">Español</a> · <a href="zh.md">简体中文</a> · <a href="ja.md">日本語</a> · <a href="ko.md">한국어</a> · <a href="de.md">Deutsch</a> · <a href="fr.md">Français</a> · <b>Italiano</b> · <a href="pt.md">Português</a> · <a href="ru.md">Русский</a>
</p>

*Questa è una traduzione del README in inglese, che fa fede in caso di differenze. Le [correzioni](../../CONTRIBUTING.md) sono benvenute.*

Una tastiera di una marca, un mouse di un'altra e un paio di cuffie di una terza significano di solito tre programmi, ognuno con i propri servizi in esecuzione in background. AllPeripheral è un'alternativa gratuita e open source: un solo piccolo servizio sul tuo computer, con una pagina per configurarli tutti.

**Versione alpha:** finora sono stati testati due dispositivi su hardware reale, entrambi su Windows. La maggior parte del codice è stata scritta da agenti IA, ed [ecco come](../how-ai-was-used.md).

- Nessun account, nessun cloud, nessuna telemetria. Si connette a internet solo se gli chiedi di cercare nuove versioni, opzione disattivata per impostazione predefinita, o di cercare firmware con fwupd su Linux, e [puoi verificarlo](../verify.md).
- Un unico eseguibile da 12 MB scritto in Rust, senza browser al suo interno. A riposo ha usato 3 MB di memoria privata, e 0,03 secondi di processore in 30 secondi (Windows 11).
- Non scrive mai firmware, solo impostazioni, profili e macro. Prima di modificare qualcosa per la prima volta salva il valore originale, quando il dispositivo permette di leggerlo, così puoi tornare indietro.
- Le tue impostazioni sono un file che puoi esportare, e il codice è software libero.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="../images/keyboard-light.png">
  <img src="../images/keyboard-dark.png" alt="Pagina della tastiera: ogni tasto mostra la sua profondità di attuazione">
</picture>

> [!IMPORTANT]
> Testati su hardware reale, su Windows: Razer Huntsman V3 Pro TKL e Logitech PRO X SUPERLIGHT 2c. Non sono stati testati su hardware reale nemmeno gli adattatori USB, le videocamere, la vibrazione dei controller diversi da quello di Xbox Series X, l'emulazione dei controller, Equalizer APO e il firmware tramite fwupd. Non ancora testati su quei due dispositivi: la riproduzione delle macro, il colore di ogni tasto, la riconnessione, la riattivazione dalla sospensione e l'uso insieme a Synapse o G HUB. Gli altri provengono dal lavoro pubblico di altri progetti liberi e aspettano qualcuno che li possieda. L'app li segnala come non testati e chiede conferma prima di applicare la prima modifica. [Raccontaci come funziona il tuo](../../CONTRIBUTING.md#report-a-device).

## Cosa puoi modificare

| | A seconda del modello |
|---|---|
| **Tastiere** | Illuminazione e colore di ogni tasto, funzione di ogni tasto, punto di attuazione, Rapid Trigger, SOCD (Snap Tap su Razer), macro, profili integrati |
| **Mouse** | DPI e relativi livelli, frequenza di polling, distanza di sollevamento, pulsanti, rotellina, sensore, illuminazione, macro, profili integrati, batteria |
| **Cuffie** | Equalizzatore, sidetone, microfono, mix gioco/chat, cancellazione del rumore, spegnimento automatico, illuminazione, batteria |
| **Adattatori USB per auricolari con cavo** | Equalizzatore a bande, con la frequenza e la larghezza di ciascuna, salvato nell'adattatore |
| **Controller** (Xbox, PlayStation, Nintendo e compatibili) | Prova di pulsanti, levette e deriva, vibrazione, luci, zone morte, curve, grilletti, funzione di ogni pulsante |
| **Stream controller** (Elgato Stream Deck, Ajazz, Mirabox e simili) | Funzione di ogni tasto, manopola o pedale, testo e colore, luminosità |
| **Videocamere** | Esposizione, colore, messa a fuoco, zoom, campo visivo e HDR, profili, anteprima con griglia e istogramma |

Ogni dispositivo ha la sua pagina con un disegno: premi un pulsante, un tasto o la rotellina per cambiarne la funzione. Le altre impostazioni sono in schede che puoi spostare, ridimensionare e nascondere, e una panoramica riunisce dispositivi, audio e scene. Puoi cercare qualsiasi impostazione (Ctrl+K), annullare le modifiche, provare pulsanti e tasti, e impostare la stessa luce su tutti i dispositivi o spegnerla quando lo schermo è bloccato e, su Windows, quando il computer non è in uso. Puoi anche spegnere le luci di notte, tra gli orari che scegli, o con una scorciatoia.

Un pulsante o un tasto configurabile può anche avviare una scorciatoia, una scena o una macro del programma. Quelle macro esistono solo su Windows e sono disattivate per impostazione predefinita. Mentre prepari una scorciatoia puoi creare la scena o la macro che le serve.

I tasti di uno stream controller fanno le stesse cose di una scorciatoia: cambiare profilo, applicare una scena, cambiare audio, silenziare il microfono, spegnere le luci, modificare un'impostazione, avviare una macro o aprire qualcosa. Il programma disegna il nome della funzione di ciascuno, oppure il testo e il colore che scegli; non si possono usare immagini proprie. Ogni profilo conserva tutti i tasti, quindi un tasto che cambia il profilo dello stream controller ti dà più pagine. Gli schermi si spengono con le altre luci. Con il computer bloccato, i tasti cambiano solo la pagina, la luminosità, le luci e l'uscita audio. Alla chiusura del programma, il dispositivo torna alla propria schermata. Prima chiudi il programma del produttore: entrambi risponderebbero agli stessi tasti. Su un sistema Linux che non indica se è bloccato (senza logind), hanno sempre questo limite: non aprono nulla, non avviano macro né scene e non silenziano il microfono. Nessuno è stato ancora testato su hardware reale.

Alcuni modelli hanno un secondo layer di funzioni, attivo finché si tiene premuto un tasto o un pulsante: Fn sulle tastiere, e G-Shift (Logitech), Hypershift (Razer) o Easy-Shift (ROCCAT) sui mouse. Se il modello di una tastiera, di un mouse o di cuffie non è noto, ha comunque la sua pagina: i suoi tasti possono avviare macro, scene, programmi e cambi di audio e, su Windows, anche i pulsanti centrale e laterali del mouse. Lo fa il computer, quindi dentro il dispositivo non cambia nulla. Se uno noto non si può aprire, la panoramica dice il motivo: lo sta usando un altro programma o manca il permesso. Ogni dispositivo ha anche un pulsante per **salvare** che dice che cosa non è stato possibile salvare e perché.

Ci sono pagine anche per il resto della scrivania, e puoi disattivare quelle che non usi:

- **Audio:** volume, bilanciamento e dispositivo predefinito di ogni uscita e microfono, una prova degli altoparlanti e una prova del microfono. Se installi [Equalizer APO](https://sourceforge.net/projects/equalizerapo/), anche un equalizzatore per tutto il computer, riduzione del rumore ed effetti voce. È facoltativo.
- **Microfoni:** volume, bilanciamento e dispositivo predefinito di ognuno, una prova dal vivo, e l'amplificazione e il guadagno automatico quando il sistema li offre. Qui c'è anche ciò che le cuffie conservano sul proprio microfono. Con Equalizer APO, qualsiasi microfono ha preimpostazioni per la voce.
- **Luci:** un effetto, una tavolozza o delle luci salvate per tutti i tuoi dispositivi.
- **Controller:** le zone morte, le curve e le modifiche ai pulsanti richiedono l'emulazione, che è disattivata per impostazione predefinita e usa driver che installi tu. [Molti giochi la vietano](../anti-cheat.md). I modelli nell'elenco dei dispositivi le conservano da soli e non ne hanno bisogno.
- **Aggiornamenti:** la versione di ogni dispositivo e la pagina ufficiale del suo produttore. Su Linux può anche installare firmware tramite fwupd.

Inoltre: profili personali per ogni dispositivo, che puoi condividere uno alla volta in un file, esportazione e importazione, avvio con il computer, dieci temi con colori, trasparenza e dimensioni a tua scelta, e dieci lingue.

L'icona accanto all'orologio apre un piccolo pannello con il profilo e la batteria di ogni dispositivo e i dispositivi audio del sistema. Passandoci sopra il mouse si vedono tutte le batterie, e al posto del logo (su macOS, accanto) può mostrare il livello di un dispositivo, o il più basso: sceglilo in **Preferenze > Batteria nell'icona**. Le scorciatoie globali cambiano profilo, aumentano, riducono o alternano un'impostazione di un dispositivo (i DPI, la luminosità, il sidetone), cambiano l'uscita o l'ingresso audio predefinito (per l'audio, per le chiamate o per entrambi), silenziano il microfono e aprono un programma, un file o una pagina web, e una scena cambia più cose insieme. Su Linux e macOS il pannello è il menu dell'icona. L'equalizzatore ha sei curve pronte e salva le tue.

<table>
  <tr>
    <td colspan="2"><img src="../images/overview-dark.png" alt="Panoramica: dispositivi, audio, microfono e scene"></td>
  </tr>
  <tr>
    <td><img src="../images/mouse-dark.png" alt="Pagina del mouse con DPI, distanza di sollevamento e frequenza di polling"></td>
    <td><img src="../images/headset-dark.png" alt="Pagina delle cuffie con l'equalizzatore"></td>
  </tr>
  <tr>
    <td><img src="../images/controllers-dark.png" alt="Pagina dei controller con la prova di pulsanti e levette"></td>
    <td><img src="../images/sound-dark.png" alt="Pagina dell'audio con ogni uscita e microfono"></td>
  </tr>
</table>

Queste schermate mostrano dispositivi di esempio, gli stessi della [demo online](https://iveliank.github.io/AllPeripheral/), che funziona nel tuo browser senza toccare i tuoi dispositivi. Le cuffie non sono state testate.

## Dispositivi supportati

**[Cerca il tuo modello nell'elenco completo](../devices.md)**, con ciò che si può modificare in ciascuno e se è stato testato.

Oltre 2900 modelli di più di 300 marche:

| | Marche con più modelli |
|---|---|
| **Mouse** (oltre 950) | ATK, Razer, Rapoo, SteelSeries, DAREU, ASUS, Corsair, VXE, VGN, Logitech, ROCCAT, Attack Shark, MCHOSE |
| **Tastiere** (oltre 1700) | Razer, Akko, Royal Kludge, Attack Shark, HATOR, Corsair, Epomaker, YUNZII, FL ESPORTS, CHERRY, MonsGeek, KeyCool, ASUS |
| **Cuffie e audio** (oltre 200) | SteelSeries, Razer, Corsair, HyperX, Logitech, ASUS, MCHOSE, Audeze, e adattatori USB di FiiO, Moondrop, Tanchjim e altri |
| **Controller** (16) | GameSir, Razer, Flydigi, 8BitDo, Logitech, BIGBIG WON, EasySMX e il DualSense Edge di Sony, quelli che conservano da soli le proprie impostazioni |
| **Stream controller** (oltre 40) | Elgato, Ajazz, Mirabox, Soomfon, Mad Dog, Mars Gaming |
| **Tappetini, basi e supporti** (oltre 40) | Razer, SteelSeries, ASUS, Cooler Master, Corsair, ROCCAT: solo le luci |

Quanto puoi modificare varia molto. In circa 500 di questi si tratta solo dell'illuminazione o del livello della batteria: cerca il tuo prima di installare.

Due driver funzionano senza elenco, perché è il dispositivo a dire che cosa sa fare: quello per Logitech HID++ e quello per le tastiere con firmware VIA o Vial di qualsiasi marca. Il secondo non è stato testato su hardware reale. Oltre 2000 tastiere VIA hanno già il loro disegno incluso; le altre richiedono un file di definizione. Anche le luci dei dispositivi che seguono lo standard di illuminazione dinamica di Windows 11 (HID LampArray) funzionano senza elenco, e nemmeno queste sono state testate su hardware reale. Le impostazioni si conservano per modello: due dispositivi identici collegati insieme compaiono come uno solo, e un secondo esemplare riceve le impostazioni e i valori originali del primo. Gli Stream Deck invece vengono distinti tra loro. Se il tuo dispositivo non c'è, [richiedilo](https://github.com/IvelianK/AllPeripheral/issues/new?template=device.yml).

## Installazione

**Windows 10 e 11.** Scarica il programma di installazione dall'[ultima versione](https://github.com/IvelianK/AllPeripheral/releases). Non chiede i diritti di amministratore. Non è ancora firmato, quindi Windows potrebbe mostrare un avviso: [controlla il file](../verify.md) prima di aprirlo. Per riaprire la pagina, usa l'icona accanto all'orologio o il menu Start. Per rimuoverlo, usa **Impostazioni > App**.

**Linux.** Scarica il `.deb`, `.rpm`, `.apk` o `.pkg.tar.zst` per la tua distribuzione, oppure il `.tar.gz` per qualsiasi altra, dall'[ultima versione](https://github.com/IvelianK/AllPeripheral/releases). I pacchetti includono le regole udev che danno al tuo utente l'accesso ai dispositivi; con il `.tar.gz` le copi tu. Le tastiere con VIA o Vial potrebbero aver bisogno di [una riga apposita](../packaging.md#keyboards-with-via-or-vial). Finché hai una sessione aperta direttamente sul computer, qualsiasi programma eseguito con il tuo utente può quindi comunicare con i dispositivi di quelle regole, tastiere comprese. Nessuno lo ha ancora provato con un dispositivo reale su Linux. [Quali sistemi sono stati controllati, e come](../packaging.md).

**macOS 11 o successivo.** Scarica `macos-universal.zip` dall'[ultima versione](https://github.com/IvelianK/AllPeripheral/releases), per chip Apple e Intel. Si avvia sui Mac di GitHub, ma nessuno lo ha ancora provato con un dispositivo reale su un Mac. Non è firmato con un certificato Apple, quindi macOS lo blocca la prima volta: [come aprirlo e quale permesso richiede](../packaging.md#macos).

Chiudi il software del produttore prima di usare AllPeripheral: due programmi che comunicano con lo stesso dispositivo si intralciano a vicenda. Puoi disinstallare quello del produttore se non ti servono i suoi aggiornamenti del firmware o le funzioni che qui mancano. Ciò che un dispositivo salva nella propria memoria resta anche quando esci da AllPeripheral; per il resto deve essere in esecuzione.

## Come funziona

```mermaid
flowchart LR
  P["Pagina nel tuo browser"] <-->|"127.0.0.1, con una chiave"| S["Servizio AllPeripheral"]
  S <-->|HID| K["Tastiera"]
  S <-->|HID| M["Mouse"]
  S <-->|HID| H["Cuffie"]
  S --- F[("Le tue impostazioni, in un file")]
```

1. Riconosce i tuoi dispositivi dal loro identificativo USB. Alcuni, come quelli Logitech HID++ e VIA, dicono che cosa supportano; per gli altri usa una tabella per ogni modello.
2. Ogni modifica viene controllata, inviata e, se il dispositivo lo permette, riletta per confermarla. Ciò che non si può leggere viene segnalato: molte cuffie accettano solo modifiche.
3. È pensato per riapplicare le tue impostazioni quando colleghi il dispositivo, accedi o riattivi il computer. La riconnessione e la riattivazione non sono ancora state testate su dispositivi reali.

Non installa driver e non guarda gli altri processi. I controller si leggono con XInput, evdev o HID, e le videocamere tramite i controlli del sistema. Lascia un'icona accanto all'orologio; chiudi la pagina quando vuoi.

Da un terminale, `--background` lo avvia senza aprire il browser e `--quit` chiude l'istanza in esecuzione.

`allperipheral --restore [file]` si avvia con l'ultima copia delle tue impostazioni, o con quel file. Ripeterlo alterna tra le ultime due. Le copie sono accanto a `config.json` e si creano da sole quando cambia la versione. Non usarlo con un file di qualcun altro: importalo da Preferenze, che prima mostra che cosa contiene.

`--scene "Nome"` applica una scena nell'istanza in esecuzione, per un collegamento sul desktop, uno Stream Deck o un'attività pianificata. La pagina delle scene ha un pulsante che copia il comando completo; in PowerShell, scrivi `&` davanti. Aspetta che la scena sia applicata e termina con 0 se è andato tutto bene, 1 se qualcosa non è riuscito, 2 se AllPeripheral non è in esecuzione, 3 se non c'è nessuna scena con quel nome e 4 se dopo due minuti e mezzo non ha ancora finito.

`--set DISPOSITIVO IMPOSTAZIONE MODIFICA` cambia un'impostazione nell'istanza in esecuzione, mostra il valore che ha adesso e termina con gli stessi numeri, con 3 se il dispositivo, l'impostazione o la modifica non hanno senso. Il dispositivo è il suo identificativo in `--status` o il suo nome, e se l'impostazione non esiste viene mostrato l'elenco di quelle che ci sono. La modifica può essere:

| Modifica | Che cosa fa |
|---|---|
| `800`, `on`, `off` o un'opzione | Imposta quel valore |
| `+100` o `-100` | Lo aumenta o lo riduce, fino al suo limite |
| `800 1600 3200` | Il successivo dell'elenco a ogni uso |
| `next` o `previous` | L'opzione successiva o la precedente |
| `=-3` | Imposta un valore negativo |

Per esempio, `allperipheral --set "Razer Huntsman V3 Pro TKL" brightness +10`. La pagina delle scorciatoie copia il comando completo di quelle che cambiano un'impostazione. Un modello che nessuno ha testato si modifica da qui solo dopo che hai accettato l'avviso nella sua pagina.

`--status` mostra i tuoi dispositivi in JSON, con la batteria, se sono in carica e il profilo, per una barra di stato o uno script. Termina con 0, con 2 se AllPeripheral non è in esecuzione e con 1 se qualcosa non è riuscito. Su Windows, invia il risultato a un altro programma o a un file, per esempio `allperipheral --status | ConvertFrom-Json`.

## Giochi e anti-cheat

AllPeripheral non legge i giochi e non inietta codice, ma nessun programma può garantire che cosa farà un anti-cheat. Snap Tap e le macro possono violare le regole di un gioco anche quando è il dispositivo stesso a eseguirli. [Leggi qui prima di giocare](../anti-cheat.md).

## Sicurezza e privacy

- Segnala una vulnerabilità in privato: [SECURITY.md](../../SECURITY.md).
- Che cosa viene salvato e dove: [PRIVACY.md](../../PRIVACY.md). Le macro vengono salvate senza crittografia, quindi non registrare password.
- Come verificare un download e che nulla esce dal tuo computer: [docs/verify.md](../verify.md).

I protocolli non sono ufficiali. Un comando sbagliato potrebbe lasciare un dispositivo mal configurato o, nel peggiore dei casi, inutilizzabile, e le condizioni di garanzia del tuo dispositivo potrebbero essere rilevanti. AllPeripheral è offerto senza garanzia, nei limiti consentiti dalla legge, come spiegano le sezioni da 15 a 17 della [licenza](../../LICENSE). Questo non limita i diritti che la legge ti riconosce.

## Confronto con altri progetti

Altri sono più maturi nel loro campo e potrebbero fare di più al caso tuo:

| Se vuoi | Guarda |
|---|---|
| Illuminazione per tutto il computer, con effetti e plugin | [OpenRGB](https://openrgb.org) |
| Razer su Linux, con driver propri | [OpenRazer](https://openrazer.github.io) con [Polychromatic](https://polychromatic.app) |
| Logitech su Linux, con associazione dei ricevitori e regole | [Solaar](https://pwr-solaar.github.io/Solaar/) |
| Mouse da gioco su Linux, dai pacchetti della tua distribuzione | [Piper](https://github.com/libratbag/piper) |
| Cuffie dalla riga di comando o da uno script | [HeadsetControl](https://github.com/Sapd/HeadsetControl) |
| Mouse e tastiere da una pagina web, senza installare nulla | [OpenMouse](https://github.com/OpenMouse-Project/openmouse) |

AllPeripheral è per chi vuole tastiera, mouse, cuffie e controller in un solo programma, senza account e senza cloud.

## Come è stata usata l'IA

Gli agenti IA hanno scritto la maggior parte del codice, sotto la direzione del maintainer: agli agenti viene detto di non scrivere mai a memoria un byte di un protocollo, il che è una regola e non una prova, perciò ogni driver indica la sua fonte per permetterti di confrontarli; ogni modifica supera gli stessi test; agenti separati cercano di dimostrare che il lavoro è sbagliato; e vale come testato solo ciò che è stato provato su un dispositivo reale. La maggior parte del supporto ai dispositivi è stata scritta in pochissimo tempo e nessuna persona indipendente l'ha revisionata. [Il metodo completo, e i suoi limiti](../how-ai-was-used.md).

## Compilare e contribuire

```sh
cargo test
cargo build --release --locked
```

Servono Rust 1.89 o successivo, da [rustup](https://rustup.rs), e un compilatore C. Testare un dispositivo, tradurre o correggere un bug: ogni aiuto è benvenuto. Comincia da [CONTRIBUTING.md](../../CONTRIBUTING.md).

## Riconoscimenti

Questo progetto esiste perché altri hanno pubblicato ciò che hanno imparato: [OpenRazer](https://github.com/openrazer/openrazer), [OpenRGB](https://github.com/CalcProgrammer1/OpenRGB), [Solaar](https://github.com/pwr-Solaar/Solaar), [libratbag](https://github.com/libratbag/libratbag), [HeadsetControl](https://github.com/Sapd/HeadsetControl), [EasyRazer](https://github.com/janeblower/easyrazer), [QMK](https://github.com/qmk/qmk_firmware), [Hubless](https://github.com/Ynnad242/hubless) e [molti altri](../../THIRD_PARTY.md). [OpenMouse](https://github.com/OpenMouse-Project/openmouse) ha ispirato l'idea.

## Marchi

AllPeripheral è un progetto indipendente, non affiliato ad alcun produttore, né sponsorizzato o approvato da alcuno di essi. I nomi di marche, prodotti e funzioni appartengono ai rispettivi proprietari e sono usati solo per indicare con quali dispositivi è compatibile. "Compatibile" significa che l'app include un protocollo per il dispositivo, testato o no. Non significa che il produttore lo abbia certificato. [Maggiori dettagli](../trademarks.md).

## Licenza

GPL-3.0. Il nostro codice è GPL-3.0-or-later; ciò che è stato adattato da HeadsetControl, OpenLinkHub, VIA e dagli altri progetti indicati come tali in THIRD_PARTY.md è GPL-3.0-only. Le parti adattate da progetti MIT e Apache-2.0 mantengono i relativi avvisi in [THIRD_PARTY.md](../../THIRD_PARTY.md). Ogni file indica la propria licenza.
