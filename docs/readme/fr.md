<p align="center"><img src="../images/banner.png" alt="AllPeripheral : une seule application locale pour les claviers, souris, casques et manettes de différentes marques" width="100%"></p>

<p align="center"><a href="https://www.bestpractices.dev/projects/18738"><img src="https://www.bestpractices.dev/projects/18738/badge" alt="OpenSSF Best Practices"></a></p>

<p align="center">
  <a href="https://github.com/IvelianK/AllPeripheral/releases">Télécharger</a> ·
  <a href="https://iveliank.github.io/AllPeripheral/">Démo en ligne</a> ·
  <a href="../devices.md">Appareils pris en charge</a> ·
  <a href="../../CONTRIBUTING.md#report-a-device">Signaler votre appareil</a> ·
  <a href="../verify.md">Vérifier par vous-même</a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <a href="es.md">Español</a> · <a href="zh.md">简体中文</a> · <a href="ja.md">日本語</a> · <a href="ko.md">한국어</a> · <a href="de.md">Deutsch</a> · <b>Français</b> · <a href="it.md">Italiano</a> · <a href="pt.md">Português</a> · <a href="ru.md">Русский</a>
</p>

*Ceci est une traduction du README anglais, qui fait foi en cas de différence. [Les corrections sont les bienvenues](../../CONTRIBUTING.md).*

Un clavier d'une marque, une souris d'une autre et un casque d'une troisième, c'est en général trois logiciels, chacun avec ses propres services en arrière-plan. AllPeripheral est une alternative gratuite et open source : un petit service sur votre ordinateur, avec une page pour tout configurer.

**Version alpha :** deux appareils testés sur du matériel réel à ce jour, tous deux sous Windows. La majeure partie du code a été écrite par des agents IA, et [voici comment](../how-ai-was-used.md).

- Pas de compte, pas de cloud, pas de télémétrie. AllPeripheral ne se connecte à Internet que si vous lui demandez de rechercher les nouvelles versions, ce qui est désactivé par défaut, ou de rechercher des firmwares avec fwupd sous Linux, et [vous pouvez le vérifier](../verify.md).
- Un seul exécutable de 12 Mo écrit en Rust, sans navigateur intégré. Au repos, il occupait 3 Mo de mémoire privée, et a utilisé 0,03 seconde de processeur en 30 secondes (Windows 11).
- Il n'écrit jamais de firmware, seulement des réglages, des profils et des macros. Avant la première modification, il enregistre la valeur d'origine, si l'appareil permet de la lire, pour que vous puissiez revenir en arrière.
- Vos réglages tiennent dans un fichier que vous pouvez exporter, et le code est un logiciel libre.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="../images/keyboard-light.png">
  <img src="../images/keyboard-dark.png" alt="Page du clavier : chaque touche affiche sa profondeur d'activation">
</picture>

> [!IMPORTANT]
> Testés sur du matériel réel, sous Windows : Razer Huntsman V3 Pro TKL et Logitech PRO X SUPERLIGHT 2c. Pas testés non plus sur du matériel réel : les adaptateurs USB, les caméras, la vibration des manettes autres que celle de la Xbox Series X, l'émulation de manettes, Equalizer APO et le firmware via fwupd. Pas encore testés sur ces deux appareils : la lecture des macros, la couleur de chaque touche, la reconnexion, la sortie de veille et le fonctionnement à côté de Synapse ou de G HUB. Les autres reposent sur le travail public d'autres projets libres et attendent quelqu'un qui les possède. L'application les signale comme non testés et demande confirmation avant la première modification. [Dites-nous comment fonctionne le vôtre](../../CONTRIBUTING.md#report-a-device).

## Ce que vous pouvez modifier

| | Selon le modèle |
|---|---|
| **Claviers** | Éclairage et couleur de chaque touche, fonction de chaque touche, point d'activation, Rapid Trigger, SOCD (Snap Tap chez Razer), macros, profils intégrés |
| **Souris** | DPI et niveaux de DPI, fréquence d'interrogation, distance de lift-off, boutons, molette, capteur, éclairage, macros, profils intégrés, batterie |
| **Casques** | Égaliseur, retour voix, micro, mixage jeu/chat, réduction de bruit active, extinction automatique, éclairage, batterie |
| **Adaptateurs USB pour écouteurs filaires** | Égaliseur par bandes, avec la fréquence et la largeur de chacune, enregistré dans l'adaptateur |
| **Manettes** (Xbox, PlayStation, Nintendo et compatibles) | Test des boutons, des sticks et de la dérive, vibration, éclairage, zones mortes, courbes, gâchettes, fonction de chaque bouton |
| **Contrôleurs de stream** (Elgato Stream Deck, Ajazz, Mirabox et similaires) | Fonction de chaque touche, bouton rotatif ou pédale, texte et couleur, luminosité |
| **Caméras** | Exposition, couleur, mise au point, zoom, champ de vision et HDR, profils, aperçu avec grille et histogramme |

Chaque appareil a sa page avec un dessin : appuyez sur un bouton, une touche ou la molette pour changer sa fonction. Les autres réglages sont dans des cartes que vous pouvez déplacer, redimensionner et masquer, et une vue d'ensemble réunit vos appareils, le son et les scènes. Vous pouvez rechercher un réglage (Ctrl+K), annuler des modifications, tester les boutons et les touches, et mettre la même lumière sur tous vos appareils ou l'éteindre quand l'écran est verrouillé et, sous Windows, quand l'ordinateur n'est pas utilisé. Vous pouvez aussi éteindre les lumières la nuit, entre les heures de votre choix, ou avec un raccourci.

Un bouton ou une touche configurable peut aussi lancer un raccourci, une scène ou une macro du programme. Ces macros n'existent que sous Windows et sont désactivées par défaut. En préparant un raccourci, vous pouvez créer la scène ou la macro dont il a besoin.

Les touches d'un contrôleur de stream font la même chose qu'un raccourci : changer de profil, appliquer une scène, changer de périphérique audio, couper le microphone, éteindre les lumières, modifier un réglage, lancer une macro ou ouvrir quelque chose. Le programme dessine le nom de la fonction de chacune, ou le texte et la couleur de votre choix ; vos propres images ne sont pas prises en charge. Chaque profil conserve toutes les touches : une touche qui change le profil du contrôleur de stream vous donne donc des pages. Les écrans s'éteignent avec les autres lumières. Quand l'ordinateur est verrouillé, les touches ne changent que la page, la luminosité, l'éclairage et la sortie audio. À la fermeture du programme, l'appareil revient à son propre écran. Fermez d'abord le programme du fabricant : les deux répondraient aux mêmes touches. Sur un système Linux qui n'indique pas s'il est verrouillé (sans logind), elles ont toujours cette limite : elles n'ouvrent rien, ne lancent ni macros ni scènes et ne coupent pas le microphone. Aucun n'a encore été testé sur du matériel réel.

Certains modèles ont une deuxième couche de fonctions, active tant qu'une touche ou un bouton est maintenu : Fn sur les claviers, et G-Shift (Logitech), Hypershift (Razer) ou Easy-Shift (ROCCAT) sur les souris. Si le modèle d'un clavier, d'une souris ou d'un casque n'est pas connu, il a quand même sa page : ses touches peuvent lancer des macros, des scènes, des programmes et des changements audio et, sous Windows, les boutons central et latéraux de la souris aussi. C'est l'ordinateur qui s'en charge : rien ne change dans l'appareil. Si un appareil connu ne peut pas être ouvert, la vue d'ensemble en donne la raison : un autre programme l'utilise ou une autorisation manque. Chaque appareil a aussi un bouton pour **enregistrer** qui indique ce qui n'a pas pu l'être et pourquoi.

Il y a aussi des pages pour le reste du bureau, et vous pouvez désactiver celles que vous n'utilisez pas :

- **Son :** volume, balance et périphérique par défaut de chaque sortie et microphone, un test des haut-parleurs et un test du microphone. Si vous installez [Equalizer APO](https://sourceforge.net/projects/equalizerapo/), aussi un égaliseur pour tout l'ordinateur, la réduction du bruit et des effets de voix. C'est facultatif.
- **Microphones :** volume, balance et périphérique par défaut de chacun, un test en direct, ainsi que son amplification et son gain automatique quand le système les propose. Ce qu'un casque conserve sur son propre microphone s'y trouve aussi. Avec Equalizer APO, tout microphone dispose de préréglages de voix.
- **Éclairage :** un effet, une palette ou un éclairage enregistré pour tous vos appareils.
- **Manettes :** les zones mortes, les courbes et les changements de boutons nécessitent l'émulation, qui est désactivée par défaut et utilise des pilotes que vous installez vous-même. [Beaucoup de jeux l'interdisent](../anti-cheat.md). Les modèles de la liste des appareils les conservent eux-mêmes et n'en ont pas besoin.
- **Mises à jour :** la version de chaque appareil et la page officielle de son fabricant. Sous Linux, cette page peut aussi installer des firmwares via fwupd.

Et aussi : vos propres profils pour chaque appareil, que vous pouvez partager un par un dans un fichier, l'export et l'import, le démarrage avec l'ordinateur, dix thèmes avec vos propres couleurs, transparence et tailles, et dix langues.

L'icône à côté de l'horloge ouvre un petit panneau avec le profil et la batterie de chaque appareil et les périphériques audio du système. Au passage de la souris, elle affiche toutes les batteries, et elle peut montrer le niveau d'un appareil, ou le plus bas, à la place du logo (sous macOS, à côté) : choisissez-le dans **Préférences > Batterie dans l'icône**. Des raccourcis globaux changent de profil, augmentent, diminuent ou alternent un réglage d'un appareil (les DPI, la luminosité, le retour voix), changent la sortie ou l'entrée audio par défaut (pour le son, pour les appels ou pour les deux), coupent le microphone et ouvrent un programme, un fichier ou une page web, et une scène change plusieurs choses à la fois. Sous Linux et macOS, le panneau est le menu de l'icône. L'égaliseur propose six courbes prêtes à l'emploi et enregistre les vôtres.

<table>
  <tr>
    <td colspan="2"><img src="../images/overview-dark.png" alt="Vue d'ensemble : appareils, audio, microphone et scènes"></td>
  </tr>
  <tr>
    <td><img src="../images/mouse-dark.png" alt="Page de la souris avec les DPI, la distance de lift-off et la fréquence d'interrogation"></td>
    <td><img src="../images/headset-dark.png" alt="Page du casque avec l'égaliseur"></td>
  </tr>
  <tr>
    <td><img src="../images/controllers-dark.png" alt="Page des manettes avec le test des boutons et des sticks"></td>
    <td><img src="../images/sound-dark.png" alt="Page du son avec chaque sortie et chaque microphone"></td>
  </tr>
</table>

Ces captures montrent des appareils d'exemple, les mêmes que dans la [démo en ligne](https://iveliank.github.io/AllPeripheral/), qui s'exécute dans votre navigateur sans toucher à vos appareils. Le casque n'a pas été testé.

## Appareils pris en charge

**[Cherchez votre modèle dans la liste complète](../devices.md)** : elle indique ce qui peut être modifié sur chacun et s'il a été testé.

Plus de 2900 modèles de plus de 300 marques :

| | Marques comptant le plus de modèles |
|---|---|
| **Souris** (plus de 950) | ATK, Razer, Rapoo, SteelSeries, DAREU, ASUS, Corsair, VXE, VGN, Logitech, ROCCAT, Attack Shark, MCHOSE |
| **Claviers** (plus de 1700) | Razer, Akko, Royal Kludge, Attack Shark, HATOR, Corsair, Epomaker, YUNZII, FL ESPORTS, CHERRY, MonsGeek, KeyCool, ASUS |
| **Casques et audio** (plus de 200) | SteelSeries, Razer, Corsair, HyperX, Logitech, ASUS, MCHOSE, Audeze, et des adaptateurs USB de FiiO, Moondrop, Tanchjim et d'autres |
| **Manettes** (16) | GameSir, Razer, Flydigi, 8BitDo, Logitech, BIGBIG WON, EasySMX et la DualSense Edge de Sony, celles qui conservent elles-mêmes leurs réglages |
| **Contrôleurs de stream** (plus de 40) | Elgato, Ajazz, Mirabox, Soomfon, Mad Dog, Mars Gaming |
| **Tapis, stations et supports** (plus de 40) | Razer, SteelSeries, ASUS, Cooler Master, Corsair, ROCCAT : seulement leur éclairage |

L'étendue des réglages varie beaucoup. Pour environ 500 modèles, elle se limite à l'éclairage ou au niveau de batterie : cherchez le vôtre avant d'installer.

Deux pilotes fonctionnent sans liste, car l'appareil indique lui-même ce qu'il sait faire : Logitech HID++, et les claviers de toute marque dotés d'un firmware VIA ou Vial. Le second n'a pas été testé sur du matériel réel. Plus de 2000 claviers VIA ont déjà leur dessin intégré ; les autres ont besoin d'un fichier de définition. L'éclairage des appareils qui suivent la norme d'éclairage dynamique de Windows 11 (HID LampArray) fonctionne aussi sans liste, et n'a pas non plus été testé sur du matériel réel. Les réglages sont conservés par modèle : deux appareils identiques branchés en même temps apparaissent comme un seul, et un second exemplaire reçoit les réglages et les valeurs d'origine du premier. Les Stream Deck, eux, sont distingués les uns des autres. Si le vôtre n'y est pas, [demandez-le](https://github.com/IvelianK/AllPeripheral/issues/new?template=device.yml).

## Installation

**Windows 10 et 11.** Téléchargez l'installateur depuis la [dernière version](https://github.com/IvelianK/AllPeripheral/releases). Il ne demande pas de droits d'administrateur. Il n'est pas encore signé, Windows peut donc afficher un avertissement : [vérifiez le fichier](../verify.md) avant de l'ouvrir. Pour rouvrir la page, utilisez l'icône à côté de l'horloge ou le menu Démarrer. Pour le désinstaller, passez par **Paramètres > Applications**.

**Linux.** Téléchargez le `.deb`, `.rpm`, `.apk` ou `.pkg.tar.zst` correspondant à votre distribution, ou le `.tar.gz` pour toute autre, depuis la [dernière version](https://github.com/IvelianK/AllPeripheral/releases). Les paquets contiennent les règles udev qui donnent à votre utilisateur l'accès aux appareils ; avec le `.tar.gz`, vous les copiez vous-même. Les claviers avec VIA ou Vial peuvent avoir besoin d'[une ligne dédiée](../packaging.md#keyboards-with-via-or-vial). Tant que votre session est ouverte sur l'ordinateur même, tout programme lancé sous votre utilisateur peut alors communiquer avec les appareils visés par ces règles, claviers compris. Personne ne l'a encore essayé avec un appareil réel sous Linux. [Quels systèmes ont été vérifiés, et comment](../packaging.md).

**macOS 11 ou version ultérieure.** Téléchargez `macos-universal.zip` depuis la [dernière version](https://github.com/IvelianK/AllPeripheral/releases), pour puces Apple et Intel. Il démarre sur les Mac de GitHub, mais personne ne l'a encore essayé avec un appareil réel sur un Mac. Il n'est pas signé avec un certificat Apple, macOS le bloque donc la première fois : [comment l'ouvrir et quelle autorisation il lui faut](../packaging.md#macos).

Fermez le logiciel du fabricant avant de l'utiliser : deux programmes qui communiquent avec le même appareil se gênent. Vous pouvez désinstaller celui du fabricant si vous n'avez pas besoin de ses mises à jour de firmware ni des fonctions qui manquent ici. Ce qu'un appareil enregistre dans sa propre mémoire est conservé quand vous quittez AllPeripheral ; pour le reste, il doit être en cours d'exécution.

## Fonctionnement

```mermaid
flowchart LR
  P["Page dans votre navigateur"] <-->|"127.0.0.1, avec une clé"| S["Service AllPeripheral"]
  S <-->|HID| K["Clavier"]
  S <-->|HID| M["Souris"]
  S <-->|HID| H["Casque"]
  S --- F[("Vos réglages, dans un fichier")]
```

1. Il reconnaît vos appareils à leur identifiant USB. Certains, comme ceux qui utilisent Logitech HID++ ou VIA, indiquent ce qu'ils prennent en charge ; pour les autres, il utilise une table par modèle.
2. Chaque modification est contrôlée, envoyée et, si l'appareil le permet, relue pour la confirmer. Ce qui ne peut pas être lu est signalé : de nombreux casques ne font qu'accepter les modifications.
3. Il est conçu pour appliquer de nouveau vos réglages quand vous connectez l'appareil, ouvrez votre session ou sortez l'ordinateur de veille. La reconnexion et la sortie de veille n'ont pas encore été testées sur des appareils réels.

Il n'installe pas de pilotes et ne regarde pas les autres processus. Les manettes sont lues avec XInput, evdev ou HID, et les caméras via les commandes du système. Il laisse une icône à côté de l'horloge ; fermez la page quand vous voulez.

Depuis un terminal, `--background` le démarre sans ouvrir le navigateur et `--quit` ferme l'instance en cours.

`allperipheral --restore [fichier]` démarre avec la dernière copie de vos réglages, ou avec ce fichier. Le répéter alterne entre les deux dernières. Les copies sont à côté de `config.json` et se font toutes seules au changement de version. Ne l'utilisez pas avec un fichier venant de quelqu'un d'autre : importez-le depuis Préférences, qui montre d'abord ce qu'il contient.

`--scene "Nom"` applique une scène dans l'instance en cours, pour un raccourci du bureau, un Stream Deck ou une tâche planifiée. La page des scènes a un bouton qui copie la commande complète ; dans PowerShell, écrivez `&` devant. La commande attend que la scène soit appliquée et se termine avec 0 si tout s'est bien passé, 1 si quelque chose a échoué, 2 si AllPeripheral n'est pas en cours d'exécution, 3 si aucune scène ne porte ce nom et 4 si, après deux minutes et demie, elle n'a pas terminé.

`--set APPAREIL RÉGLAGE CHANGEMENT` change un réglage dans l'instance en cours, affiche la valeur qu'il a maintenant et se termine avec les mêmes numéros, avec 3 si l'appareil, le réglage ou le changement n'a pas de sens. L'appareil est son identifiant dans `--status` ou son nom, et si le réglage n'existe pas, la commande donne la liste de ceux qui existent. Le changement peut être :

| Changement | Effet |
|---|---|
| `800`, `on`, `off` ou une option | Applique cette valeur |
| `+100` ou `-100` | L'augmente ou la diminue, jusqu'à sa limite |
| `800 1600 3200` | La suivante de la liste à chaque utilisation |
| `next` ou `previous` | L'option suivante ou la précédente |
| `=-3` | Applique une valeur négative |

Par exemple, `allperipheral --set "Razer Huntsman V3 Pro TKL" brightness +10`. La page des raccourcis copie la commande complète de ceux qui changent un réglage. Un modèle que personne n'a testé ne peut être modifié d'ici qu'une fois que vous avez accepté l'avertissement dans sa page.

`--status` affiche vos appareils en JSON, avec leur batterie, s'ils sont en charge et leur profil, pour une barre d'état ou un script. La commande se termine avec 0, avec 2 si AllPeripheral n'est pas en cours d'exécution et avec 1 si quelque chose a échoué. Sous Windows, envoyez le résultat vers un autre programme ou un fichier, par exemple `allperipheral --status | ConvertFrom-Json`.

## Jeux et anti-triche

AllPeripheral ne lit pas les jeux et n'injecte pas de code, mais aucun programme ne peut garantir le comportement d'un anti-triche. Snap Tap et les macros peuvent enfreindre les règles d'un jeu, même quand c'est l'appareil lui-même qui les exécute. [Lisez ceci avant de jouer](../anti-cheat.md).

## Sécurité et confidentialité

- Signaler une vulnérabilité en privé : [SECURITY.md](../../SECURITY.md).
- Ce qui est stocké, et où : [PRIVACY.md](../../PRIVACY.md). Les macros sont stockées sans chiffrement, n'enregistrez donc pas de mots de passe.
- Comment vérifier un téléchargement et s'assurer que rien ne sort de votre ordinateur : [docs/verify.md](../verify.md).

Les protocoles ne sont pas officiels. Une mauvaise commande pourrait laisser un appareil mal configuré ou, dans le pire des cas, inutilisable, et les conditions de garantie de votre appareil peuvent avoir leur importance. AllPeripheral est fourni sans garantie, dans les limites autorisées par la loi, comme l'expliquent les sections 15 à 17 de la [licence](../../LICENSE). Cela ne limite pas les droits que la loi vous accorde.

## Comparaison avec d'autres projets

D'autres sont plus mûrs dans leur domaine et vous conviendront peut-être mieux :

| Si vous cherchez | Regardez |
|---|---|
| L'éclairage de tout l'ordinateur, avec effets et plugins | [OpenRGB](https://openrgb.org) |
| Razer sous Linux, avec ses propres pilotes | [OpenRazer](https://openrazer.github.io) avec [Polychromatic](https://polychromatic.app) |
| Logitech sous Linux, avec appairage du récepteur et règles | [Solaar](https://pwr-solaar.github.io/Solaar/) |
| Les souris gaming sous Linux, depuis les paquets de votre distribution | [Piper](https://github.com/libratbag/piper) |
| Les casques en ligne de commande ou depuis un script | [HeadsetControl](https://github.com/Sapd/HeadsetControl) |
| Les souris et claviers depuis une page web, sans rien installer | [OpenMouse](https://github.com/OpenMouse-Project/openmouse) |

AllPeripheral s'adresse à ceux qui veulent clavier, souris, casque et manette dans un seul programme, sans compte ni cloud.

## Comment l'IA a été utilisée

Des agents IA ont écrit la majeure partie du code, sous la direction du mainteneur. Ils ont pour consigne de ne jamais écrire de mémoire un seul octet d'un protocole ; c'est une règle et non une preuve, chaque pilote cite donc sa source pour que vous puissiez comparer. Chaque modification passe les mêmes tests, des agents distincts cherchent à prouver que le travail est faux, et seul un appareil réel compte comme testé. La prise en charge des appareils a été écrite en majeure partie en très peu de temps, et aucune personne indépendante ne l'a relue. [La méthode complète, et ses limites](../how-ai-was-used.md).

## Compiler et contribuer

```sh
cargo test
cargo build --release --locked
```

Il faut Rust 1.89 ou plus récent, depuis [rustup](https://rustup.rs), et un compilateur C. Tester un appareil, traduire ou corriger un bug, tout est bienvenu : commencez par [CONTRIBUTING.md](../../CONTRIBUTING.md).

## Remerciements

Ce projet existe parce que d'autres ont publié ce qu'ils avaient appris : [OpenRazer](https://github.com/openrazer/openrazer), [OpenRGB](https://github.com/CalcProgrammer1/OpenRGB), [Solaar](https://github.com/pwr-Solaar/Solaar), [libratbag](https://github.com/libratbag/libratbag), [HeadsetControl](https://github.com/Sapd/HeadsetControl), [EasyRazer](https://github.com/janeblower/easyrazer), [QMK](https://github.com/qmk/qmk_firmware), [Hubless](https://github.com/Ynnad242/hubless) et [bien d'autres](../../THIRD_PARTY.md). [OpenMouse](https://github.com/OpenMouse-Project/openmouse) a inspiré l'idée.

## Marques

AllPeripheral est un projet indépendant, qui n'est ni affilié à un fabricant, ni sponsorisé ou approuvé par l'un d'eux. Les noms de marques, de produits et de fonctions appartiennent à leurs propriétaires et ne servent qu'à indiquer avec quels appareils il est compatible. « Compatible » signifie que l'application contient un protocole pour l'appareil, testé ou non. Cela ne signifie pas que son fabricant l'a certifiée. [Plus de détails](../trademarks.md).

## Licence

GPL-3.0. Notre propre code est sous GPL-3.0-or-later ; ce qui a été adapté de HeadsetControl, d'OpenLinkHub, de VIA et des autres projets indiqués comme tels dans THIRD_PARTY.md est sous GPL-3.0-only. Les parties adaptées de projets sous MIT et Apache-2.0 conservent leurs mentions dans [THIRD_PARTY.md](../../THIRD_PARTY.md). Chaque fichier indique sa licence.
