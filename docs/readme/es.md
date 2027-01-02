<p align="center"><img src="../images/banner.png" alt="AllPeripheral: una sola aplicación local para teclados, ratones, auriculares y mandos de distintas marcas" width="100%"></p>

<p align="center"><a href="https://www.bestpractices.dev/projects/18738"><img src="https://www.bestpractices.dev/projects/18738/badge" alt="OpenSSF Best Practices"></a></p>

<p align="center">
  <a href="https://github.com/IvelianK/AllPeripheral/releases">Descargar</a> ·
  <a href="https://iveliank.github.io/AllPeripheral/">Demo en vivo</a> ·
  <a href="../devices.md">Dispositivos compatibles</a> ·
  <a href="../../CONTRIBUTING.md#report-a-device">Informa sobre tu dispositivo</a> ·
  <a href="../verify.md">Compruébalo por tu cuenta</a>
</p>

<p align="center">
  <a href="../../README.md">English</a> · <b>Español</b> · <a href="zh.md">简体中文</a> · <a href="ja.md">日本語</a> · <a href="ko.md">한국어</a> · <a href="de.md">Deutsch</a> · <a href="fr.md">Français</a> · <a href="it.md">Italiano</a> · <a href="pt.md">Português</a> · <a href="ru.md">Русский</a>
</p>

*Esto es una traducción del README en inglés, que es el que vale si hay diferencias. Las [correcciones](../../CONTRIBUTING.md) son bienvenidas.*

Tener un teclado de una marca, un ratón de otra y unos auriculares de una tercera suele suponer tres programas, cada uno con sus propios servicios en segundo plano. AllPeripheral es una alternativa gratuita y de código abierto: un único servicio pequeño en tu equipo, con una página para configurarlos todos.

**Versión alfa:** de momento hay dos dispositivos probados con hardware real, ambos en Windows. La mayor parte del código la han escrito agentes de IA, y [así se ha hecho](../how-ai-was-used.md).

- Sin cuenta, sin nube y sin telemetría. Solo se conecta a internet si le pides que busque versiones nuevas, algo desactivado por defecto, o que busque firmware con fwupd en Linux, y [puedes comprobarlo](../verify.md).
- Un solo ejecutable de 12 MB escrito en Rust, sin ningún navegador dentro. En reposo ha usado 3 MB de memoria privada, y 0,03 segundos de procesador en 30 segundos (Windows 11).
- Nunca escribe firmware, solo ajustes, perfiles y macros. Antes del primer cambio guarda el valor original, si el dispositivo permite leerlo, para que puedas volver atrás.
- Tus ajustes son un archivo que puedes exportar, y el código es software libre.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="../images/keyboard-light.png">
  <img src="../images/keyboard-dark.png" alt="Página del teclado: cada tecla muestra su profundidad de actuación">
</picture>

> [!IMPORTANT]
> Probados con hardware real, en Windows: Razer Huntsman V3 Pro TKL y Logitech PRO X SUPERLIGHT 2c. Tampoco se han probado con hardware real: los adaptadores USB, las cámaras, la vibración de los mandos que no sean el de Xbox Series X, la emulación de mandos, Equalizer APO y el firmware con fwupd. Todavía sin probar en esos dos: la reproducción de macros, el color de cada tecla, la reconexión, la vuelta del reposo y el uso a la vez que Synapse o G HUB. Los demás proceden del trabajo público de otros proyectos libres y están a la espera de alguien que los tenga. La aplicación los marca como sin probar y pregunta antes del primer cambio. [Cuéntanos cómo funciona el tuyo](../../CONTRIBUTING.md#report-a-device).

## Qué puedes cambiar

| | Según el modelo |
|---|---|
| **Teclados** | Iluminación y color de cada tecla, qué hace cada tecla, punto de actuación, Rapid Trigger, SOCD (Snap Tap en Razer), macros, perfiles internos |
| **Ratones** | DPI y sus etapas, tasa de sondeo, altura de despegue, botones, rueda, sensor, iluminación, macros, perfiles internos, batería |
| **Auriculares** | Ecualizador, retorno del micrófono, micrófono, mezcla de juego y chat, cancelación de ruido, apagado automático, iluminación, batería |
| **Adaptadores USB para auriculares con cable** | Ecualizador por bandas, con la frecuencia y el ancho de cada una, guardado en el adaptador |
| **Mandos** (Xbox, PlayStation, Nintendo y compatibles) | Prueba de botones, sticks y deriva, vibración, luces, zonas muertas, curvas, gatillos, qué hace cada botón |
| **Botoneras** (Elgato Stream Deck, Ajazz, Mirabox y similares) | Qué hace cada tecla, rueda o pedal, su texto y su color, brillo |
| **Cámaras** | Exposición, color, enfoque, zoom, campo de visión y HDR, perfiles, vista previa con cuadrícula e histograma |

Cada dispositivo tiene su página con un dibujo: pulsa un botón, una tecla o la rueda para cambiar lo que hace. Los demás ajustes van en tarjetas que puedes mover, cambiar de tamaño y ocultar, y un resumen reúne tus dispositivos, el audio y las escenas. Puedes buscar cualquier ajuste (Ctrl+K), deshacer cambios, probar botones y teclas, y poner la misma luz en todos tus dispositivos o apagarla con la pantalla bloqueada y, en Windows, cuando no se usa el equipo. También puedes apagar las luces por la noche, entre las horas que elijas, o con un atajo.

Un botón o una tecla configurable también puede lanzar un atajo, una escena o una macro del programa. Esas macros solo existen en Windows y vienen desactivadas. Mientras preparas un atajo puedes crear la escena o la macro que necesita.

Las teclas de una botonera hacen lo mismo que un atajo: cambiar de perfil, aplicar una escena, cambiar de audio, silenciar el micrófono, apagar las luces, cambiar un ajuste, lanzar una macro o abrir algo. El programa dibuja el nombre de lo que hace cada una, o el texto y el color que elijas; no se pueden poner imágenes propias. Cada perfil guarda todas las teclas, así que una tecla que cambie el perfil de la botonera te da páginas. Las pantallas se apagan con las demás luces. Con el equipo bloqueado, las teclas solo cambian la página, el brillo, las luces y la salida de audio. Al cerrar el programa, el dispositivo vuelve a su propia pantalla. Cierra antes el programa de su fabricante: los dos responderían a las mismas teclas. En un sistema Linux que no dice si está bloqueado (sin logind), siempre tienen ese límite: no abren nada, no lanzan macros ni escenas y no silencian el micrófono. Ninguna se ha probado aún con hardware real.

Algunos modelos tienen una segunda capa de funciones, que se usa al mantener pulsada una tecla o un botón: Fn en los teclados, y G-Shift (Logitech), Hypershift (Razer) o Easy-Shift (ROCCAT) en los ratones. Si no se conoce el modelo de un teclado, un ratón o unos auriculares, tienen igualmente su página: sus teclas pueden lanzar macros, escenas, programas y cambios de audio y, en Windows, también los botones central y laterales del ratón. Lo hace el equipo, así que dentro del dispositivo no cambia nada. Si uno conocido no se puede abrir, el resumen dice por qué: lo está usando otro programa o faltan permisos. Cada dispositivo tiene además un botón **Guardar** que dice qué no se ha podido guardar y el motivo.

También hay páginas para el resto del escritorio, y puedes desactivar las que no uses:

- **Sonido:** volumen, balance y dispositivo predeterminado de cada salida y micrófono, una prueba de altavoces y una prueba del micrófono. Si instalas [Equalizer APO](https://sourceforge.net/projects/equalizerapo/), también un ecualizador para todo el equipo, reducción de ruido y efectos de voz. Es opcional.
- **Micrófonos:** volumen, balance y dispositivo predeterminado de cada uno, una prueba en directo, y su refuerzo y ganancia automática cuando el sistema los ofrece. También está aquí lo que unos auriculares guardan sobre su propio micrófono. Con Equalizer APO, cualquier micrófono tiene preajustes de voz.
- **Luces:** un efecto, una paleta o unas luces guardadas para todos tus dispositivos.
- **Mandos:** las zonas muertas, las curvas y los cambios de botones necesitan la emulación, que viene desactivada y usa controladores que instalas tú. [Muchos juegos la prohíben](../anti-cheat.md). Los modelos de la lista de dispositivos los guardan ellos mismos y no la necesitan.
- **Actualizaciones:** la versión que tiene cada dispositivo y la página oficial de su fabricante. En Linux también puede instalar firmware con fwupd.

Además: perfiles propios para cada dispositivo, que puedes compartir uno a uno en un archivo, exportar e importar, inicio con el equipo, diez temas con tus propios colores, transparencia y tamaños, y diez idiomas.

El icono junto al reloj abre un panel pequeño con el perfil y la batería de cada dispositivo y los dispositivos de audio del sistema. Al poner el ratón encima se ven todas las baterías, y en lugar del logotipo (en macOS, a su lado) puede mostrar el nivel de un dispositivo, o el más bajo: elígelo en **Preferencias > Batería en el icono**. Los atajos globales cambian de perfil, suben, bajan o alternan un ajuste de un dispositivo (los DPI, el brillo, el retorno del micrófono), cambian la salida o la entrada de audio predeterminada (para sonido, para llamadas o para ambas), silencian el micrófono y abren un programa, un archivo o una página web, y una escena cambia varias cosas a la vez. En Linux y macOS el panel es el menú del icono. El ecualizador trae seis curvas listas y guarda las tuyas.

<table>
  <tr>
    <td colspan="2"><img src="../images/overview-dark.png" alt="Página de resumen: dispositivos, audio, micrófono y escenas"></td>
  </tr>
  <tr>
    <td><img src="../images/mouse-dark.png" alt="Página del ratón con DPI, altura de despegue y tasa de sondeo"></td>
    <td><img src="../images/headset-dark.png" alt="Página de los auriculares con el ecualizador"></td>
  </tr>
  <tr>
    <td><img src="../images/controllers-dark.png" alt="Página de mandos con la prueba de botones y sticks"></td>
    <td><img src="../images/sound-dark.png" alt="Página de sonido con cada salida y micrófono"></td>
  </tr>
</table>

Estas capturas muestran dispositivos de ejemplo, los mismos que la [demo en vivo](https://iveliank.github.io/AllPeripheral/), que funciona en tu navegador sin tocar tus dispositivos. Los auriculares no se han probado.

## Dispositivos compatibles

**[Busca tu modelo en la lista completa](../devices.md)**, con lo que se puede cambiar en cada uno y si se ha probado.

Más de 2900 modelos de más de 300 marcas:

| | Marcas con más modelos |
|---|---|
| **Ratones** (más de 950) | ATK, Razer, Rapoo, SteelSeries, DAREU, ASUS, Corsair, VXE, VGN, Logitech, ROCCAT, Attack Shark, MCHOSE |
| **Teclados** (más de 1700) | Razer, Akko, Royal Kludge, Attack Shark, HATOR, Corsair, Epomaker, YUNZII, FL ESPORTS, CHERRY, MonsGeek, KeyCool, ASUS |
| **Auriculares y audio** (más de 200) | SteelSeries, Razer, Corsair, HyperX, Logitech, ASUS, MCHOSE, Audeze, y adaptadores USB de FiiO, Moondrop, Tanchjim y otros |
| **Mandos** (16) | GameSir, Razer, Flydigi, 8BitDo, Logitech, BIGBIG WON, EasySMX y el DualSense Edge de Sony, los que guardan sus ajustes ellos mismos |
| **Botoneras** (más de 40) | Elgato, Ajazz, Mirabox, Soomfon, Mad Dog, Mars Gaming |
| **Alfombrillas, bases y soportes** (más de 40) | Razer, SteelSeries, ASUS, Cooler Master, Corsair, ROCCAT: solo sus luces |

Lo que puedes cambiar varía mucho de uno a otro. En unos 500 es solo la iluminación o el nivel de batería: busca el tuyo antes de instalar.

Dos controladores funcionan sin lista, porque el propio dispositivo dice lo que sabe hacer: el de Logitech HID++ y el de teclados con firmware VIA o Vial de cualquier marca. El segundo no se ha probado con hardware real. Más de 2000 teclados VIA ya traen su dibujo incluido; los demás necesitan un fichero de definición. Las luces de los dispositivos que siguen el estándar de iluminación dinámica de Windows 11 (HID LampArray) también funcionan sin lista, y tampoco se han probado con hardware real. Los ajustes se guardan por modelo: dos dispositivos idénticos conectados a la vez aparecen como uno solo, y una segunda unidad recibe los ajustes y los valores originales de la primera. Las Stream Deck sí se distinguen entre ellas. Si tu dispositivo no está, [pídelo](https://github.com/IvelianK/AllPeripheral/issues/new?template=device.yml).

## Instalación

**Windows 10 y 11.** Descarga el instalador de la [última versión](https://github.com/IvelianK/AllPeripheral/releases). No pide permisos de administrador. Aún no está firmado, así que Windows puede mostrar un aviso: [comprueba el archivo](../verify.md) antes de abrirlo. Para volver a abrir la página, usa el icono que hay junto al reloj o el menú Inicio. Para quitarlo, ve a **Configuración > Aplicaciones**.

**Linux.** Descarga el `.deb`, `.rpm`, `.apk` o `.pkg.tar.zst` de tu distribución, o el `.tar.gz` para cualquier otra, de la [última versión](https://github.com/IvelianK/AllPeripheral/releases). Los paquetes incluyen las reglas de udev que dan a tu usuario acceso a los dispositivos; con el `.tar.gz` las copias tú. Los teclados con VIA o Vial pueden necesitar [una línea propia](../packaging.md#keyboards-with-via-or-vial). Mientras tengas la sesión abierta en el propio equipo, cualquier programa que se ejecute con tu usuario podrá comunicarse con los dispositivos de esas reglas, teclados incluidos. Nadie lo ha probado todavía con un dispositivo real en Linux. [Qué sistemas se han comprobado, y cómo](../packaging.md).

**macOS 11 o posterior.** Descarga `macos-universal.zip` de la [última versión](https://github.com/IvelianK/AllPeripheral/releases), para Apple silicon e Intel. Arranca en los Mac de GitHub, pero nadie lo ha probado aún con un dispositivo real en un Mac. No está firmado con un certificado de Apple, así que macOS lo bloquea la primera vez: [cómo abrirlo y qué permiso necesita](../packaging.md#macos).

Cierra el software del fabricante antes de usar AllPeripheral: dos programas que hablan con el mismo dispositivo se estorban. Puedes desinstalar el del fabricante si no necesitas sus actualizaciones de firmware ni las funciones que aquí faltan. Lo que un dispositivo guarda en su propia memoria se mantiene al salir de AllPeripheral; lo demás necesita que esté en marcha.

## Cómo funciona

```mermaid
flowchart LR
  P["Página en tu navegador"] <-->|"127.0.0.1, con una clave"| S["Servicio de AllPeripheral"]
  S <-->|HID| K["Teclado"]
  S <-->|HID| M["Ratón"]
  S <-->|HID| H["Auriculares"]
  S --- F[("Tus ajustes, en un archivo")]
```

1. Reconoce tus dispositivos por su identificador USB. Algunos, como los de Logitech HID++ y VIA, dicen qué admiten; para el resto usa una tabla por modelo.
2. Cada cambio se comprueba, se envía y, si el dispositivo lo permite, se vuelve a leer para confirmarlo. Lo que no se puede leer queda marcado: muchos auriculares solo aceptan cambios.
3. Está pensado para volver a aplicar tus ajustes cuando conectas el dispositivo, inicias sesión o el equipo sale del reposo. La reconexión y la vuelta del reposo aún no se han probado con dispositivos reales.

No instala controladores ni mira otros procesos. Los mandos se leen con XInput, evdev o HID, y las cámaras mediante los controles del sistema. Deja un icono junto al reloj; cierra la página cuando quieras.

Desde un terminal, `--background` lo inicia sin abrir el navegador y `--quit` cierra la copia en ejecución.

`allperipheral --restore [archivo]` arranca con la última copia de tus ajustes, o con ese archivo. Repetirlo alterna entre las dos últimas. Las copias están junto a `config.json` y se hacen solas al cambiar de versión. No lo uses con un archivo de otra persona: impórtalo desde Preferencias, que primero muestra lo que trae.

`--scene "Nombre"` aplica una escena en la copia en ejecución, para un acceso directo, un Stream Deck o una tarea programada. La página de las escenas tiene un botón que copia la orden completa; en PowerShell, escribe `&` delante. Espera a que la escena se aplique y termina con 0 si todo fue bien, 1 si algo falló, 2 si AllPeripheral no está en marcha, 3 si no hay ninguna escena con ese nombre y 4 si pasados dos minutos y medio sigue en ello.

`--set DISPOSITIVO AJUSTE CAMBIO` cambia un ajuste en la copia en ejecución, escribe el valor que tiene ahora y termina con los mismos números, con 3 si el dispositivo, el ajuste o el cambio no tienen sentido. El dispositivo es su identificador en `--status` o su nombre, y si el ajuste no existe, muestra la lista de los que hay. El cambio puede ser:

| Cambio | Qué hace |
|---|---|
| `800`, `on`, `off` o una opción | Pone ese valor |
| `+100` o `-100` | Lo sube o lo baja, hasta su límite |
| `800 1600 3200` | El siguiente de la lista en cada uso |
| `next` o `previous` | La opción siguiente o la anterior |
| `=-3` | Pone un valor negativo |

Por ejemplo, `allperipheral --set "Razer Huntsman V3 Pro TKL" brightness +10`. La página de los atajos copia la orden completa de los que cambian un ajuste. Un modelo que nadie ha probado solo se cambia desde aquí cuando ya has aceptado el aviso en su página.

`--status` escribe tus dispositivos en JSON, con su batería, si se están cargando y su perfil, para una barra de estado o un script. Termina con 0, con 2 si AllPeripheral no está en marcha y con 1 si algo falló. En Windows, envíalo a otro programa o a un archivo, por ejemplo `allperipheral --status | ConvertFrom-Json`.

## Juegos y anti-cheat

AllPeripheral no lee los juegos ni inyecta código, pero ningún programa puede garantizar lo que hará un anti-cheat. Snap Tap y las macros pueden incumplir las normas de un juego aunque las ejecute el propio dispositivo. [Lee esto antes de jugar](../anti-cheat.md).

## Seguridad y privacidad

- Informa de una vulnerabilidad en privado: [SECURITY.md](../../SECURITY.md).
- Qué se guarda y dónde: [PRIVACY.md](../../PRIVACY.md). Las macros se guardan sin cifrar, así que no grabes contraseñas.
- Cómo verificar una descarga y que nada sale de tu equipo: [docs/verify.md](../verify.md).

Los protocolos no son oficiales. Una orden equivocada podría dejar un dispositivo mal configurado o, en el peor de los casos, inservible, y las condiciones de garantía de tu dispositivo pueden ser relevantes. AllPeripheral se ofrece sin garantía, en la medida en que lo permita la ley, como explican las secciones 15 a 17 de la [licencia](../../LICENSE). Esto no limita los derechos que te da la ley.

## Comparado con otros proyectos

Hay otros más maduros en su campo, y puede que te convengan más:

| Si buscas | Mira |
|---|---|
| Iluminación para todo el equipo, con efectos y complementos | [OpenRGB](https://openrgb.org) |
| Razer en Linux, con controladores propios | [OpenRazer](https://openrazer.github.io) con [Polychromatic](https://polychromatic.app) |
| Logitech en Linux, con emparejamiento de receptores y reglas | [Solaar](https://pwr-solaar.github.io/Solaar/) |
| Ratones para jugar en Linux, desde los paquetes de tu distribución | [Piper](https://github.com/libratbag/piper) |
| Auriculares desde la línea de comandos o un script | [HeadsetControl](https://github.com/Sapd/HeadsetControl) |
| Ratones y teclados desde una página web, sin instalar nada | [OpenMouse](https://github.com/OpenMouse-Project/openmouse) |

AllPeripheral es para quien quiere teclado, ratón, auriculares y mando en un solo programa, sin cuenta ni nube.

## Cómo se ha usado la IA

La mayor parte del código la han escrito agentes de IA, dirigidos por el responsable del proyecto: los agentes tienen orden de no escribir nunca de memoria un byte de un protocolo, lo cual es una norma y no una prueba, así que cada controlador indica su fuente para que puedas cotejarlo; todos los cambios pasan las mismas pruebas; otros agentes distintos intentan demostrar que el trabajo está mal; y solo cuenta como probado lo que se prueba en un dispositivo real. La compatibilidad con la mayoría de los dispositivos se ha escrito en muy poco tiempo y no la ha revisado ninguna persona independiente. [El método completo, y sus límites](../how-ai-was-used.md).

## Compilar y colaborar

```sh
cargo test
cargo build --release --locked
```

Necesitas Rust 1.89 o posterior, de [rustup](https://rustup.rs), y un compilador de C. Probar un dispositivo, traducir o corregir un fallo: todo es bienvenido. Empieza por [CONTRIBUTING.md](../../CONTRIBUTING.md).

## Créditos

Este proyecto existe porque otros publicaron lo que aprendieron: [OpenRazer](https://github.com/openrazer/openrazer), [OpenRGB](https://github.com/CalcProgrammer1/OpenRGB), [Solaar](https://github.com/pwr-Solaar/Solaar), [libratbag](https://github.com/libratbag/libratbag), [HeadsetControl](https://github.com/Sapd/HeadsetControl), [EasyRazer](https://github.com/janeblower/easyrazer), [QMK](https://github.com/qmk/qmk_firmware), [Hubless](https://github.com/Ynnad242/hubless) y [muchos más](../../THIRD_PARTY.md). [OpenMouse](https://github.com/OpenMouse-Project/openmouse) inspiró la idea.

## Marcas registradas

AllPeripheral es un proyecto independiente, sin relación con ningún fabricante ni patrocinio o aprobación de ninguno. Los nombres de marcas, productos y funciones pertenecen a sus dueños y solo se usan para decir con qué dispositivos es compatible. «Compatible» significa que la aplicación incluye un protocolo para el dispositivo, probado o no. No significa que su fabricante lo haya certificado. [Más detalles](../trademarks.md).

## Licencia

GPL-3.0. Nuestro propio código es GPL-3.0-or-later; lo adaptado de HeadsetControl, OpenLinkHub, VIA y los demás proyectos que figuran así en THIRD_PARTY.md es GPL-3.0-only. Las partes adaptadas de proyectos MIT y Apache-2.0 conservan esos avisos en [THIRD_PARTY.md](../../THIRD_PARTY.md). Cada archivo indica su licencia.
