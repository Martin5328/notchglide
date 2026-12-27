# NotchGlide — Corrige los saltos de la rueda del mouse en Windows

[English](README.md) · Windows x64 · Rust · Win32

**¿La rueda del mouse sube cuando bajas por una página?** Si el scroll del ratón cambia de sentido por momentos, NotchGlide puede corregir esos saltos por software. El primer giro fija la dirección. Los siguientes mantienen ese sentido hasta que pasan **500 ms sin mover la rueda**.

**Descarga para Windows x64** · En [Releases](https://github.com/Martin5328/notchglide/releases/latest), elige `NotchGlide-0.3.0-windows-x64.zip`. Extrae el ZIP y abre `NotchGlide.exe` con doble clic para probarlo durante esta sesión. Funciona sin instalar Rust, crear una cuenta ni añadir otro controlador. El ejecutable no tiene firma digital. [Cómo cerrarlo](#controles) · [Compilar desde el código](#compilación)

![La rueda envía abajo, arriba, abajo, arriba y abajo. NotchGlide entrega cinco giros hacia abajo.](assets/cover-es.png)

## ¿Me sirve para el problema de mi ratón?

| Lo que te pasa | Qué probar |
|---|---|
| Giras hacia abajo de forma continua, pero la página a veces salta hacia arriba en varias aplicaciones. | Empieza con los 500 ms de NotchGlide. Es el fallo para el que se diseñó. |
| Probaste un filtro que descarta giros y ahora avanzas muy poco al bajar por una página larga. | Prueba la corrección de dirección. Mantiene la intensidad de los giros habituales, incluso cuando llegan invertidos. |
| Cambias de sentido rápidamente al leer o editar código. | Prueba 300 ms o activa `smart_reverse`. Con el bloqueo predeterminado, un cambio intencionado rápido puede salir al revés. |
| Un solo paso de la rueda produce varios eventos. | Puede convenirte un filtro que descarte duplicados. Si corriges pulsos adicionales, la página puede avanzar demasiado. |
| La rueda siempre gira al revés o directamente no responde. | Revisa la configuración de desplazamiento o el hardware. NotchGlide sigue al primer giro y necesita recibir eventos. |

## ¿Cómo corrige el scroll que se vuelve loco?

Imagina cinco pasos separados por 80 ms. El tercero llega en sentido contrario.

| Método | Resultado | Pasos entregados |
|---|---|---|
| Ratón sin filtro | ↓ ↓ ↑ ↓ ↓ | 5, con un salto |
| Descartar el paso contrario | ↓ ↓ · ↓ ↓ | 4 |
| **NotchGlide con los ajustes iniciales** | **↓ ↓ ↓ ↓ ↓** | **5 en el sentido deseado** |

Es un ejemplo de funcionamiento. El primer giro pasa de inmediato. Cada giro procesado, incluso uno corregido, reinicia el contador. Mover el puntero y hacer clic no afectan al plazo. Si inviertes a los 499 ms, el filtro corrige ese giro. Si dejas pasar al menos 500 ms sin girar la rueda, puedes cambiar de dirección.

**¿Y si el primer giro sale mal?** El filtro puede mantener ese error hasta que hagas una pausa. Con `first_guard=true`, si el segundo y el tercer giro contradicen al primero, el programa rectifica desde el tercero. Los anteriores ya se enviaron.

## Controles

Cierra otros filtros de rueda. NotchGlide funciona en segundo plano sin icono en la bandeja. Busca `NotchGlide.exe` en el Administrador de tareas. Abre PowerShell en la carpeta que extrajiste y ejecuta solo el comando que necesites.

```powershell
.\NotchGlide.exe --toggle     # Pausar o reanudar para comparar
.\NotchGlide.exe --quit       # Cerrar sin desinstalar
.\NotchGlide.exe --install    # Opcional. Instalar e iniciar con Windows
```

La instalación copia el programa en `%LOCALAPPDATA%\NotchGlide`, lo abre y configura el inicio automático para tu cuenta. Respeta los ajustes existentes. Si está instalado, cerrarlo mantiene el próximo inicio automático. Si solo lo probaste durante la sesión, puedes cerrarlo y borrar la carpeta extraída.

## Cómo comprobar si funciona

1. En una página larga, gira la rueda despacio en una sola dirección y observa si la página salta en sentido contrario.
2. Pausa el filtro con `--toggle`, repite el movimiento y reanuda con el mismo comando. Prueba otra aplicación para descartar un problema de esa página.
3. Tras instalarlo, usa `--stats` y abre `%LOCALAPPDATA%\NotchGlide\stats.txt`. El contador `sent` indica cuántos eventos corregidos aceptó Windows. No puede distinguir si un cambio de dirección fue intencionado.

## Ajustes

Después de instalarlo, edita este archivo. Guarda y cierra el Bloc de notas antes de reiniciar la copia instalada.

```powershell
$app = "$env:LOCALAPPDATA\NotchGlide\NotchGlide.exe"
notepad "$env:LOCALAPPDATA\NotchGlide\config.txt"
# Tras guardar el archivo, reinicia la copia instalada
& $app --install
```

| Ajuste | Valor inicial | Cuándo cambiarlo |
|---|---|---|
| `timeout_ms` | 500 | Prueba 300 para invertir antes o 700 si giras despacio. Admite de 10 a 60000 ms. |
| `mode` | idle | `first` cuenta desde el primer giro y puede cambiar la dirección a mitad de un desplazamiento largo. |
| `smart_reverse` | false | Usa `true` para poder cambiar de sentido con varios giros seguidos en contra. |
| `reverse_threshold` | 3 | Giros consecutivos necesarios con `smart_reverse`. Admite de 2 a 20. |
| `first_guard` | false | Rectifica en el tercer giro si el segundo y el tercero contradicen al primero. Los anteriores ya se habrán entregado. |
| `hotkey` | false | Activa Ctrl + Alt + F10 para pausar y reanudar si el atajo está disponible. |
| `auto_recover` | true | Intenta renovar el filtro tras un intervalo de un minuto sin eventos del ratón. |
| `debug` | false | Guarda los giros en `scroll.log` para diagnosticar problemas. |

## Alcance y privacidad

El programa intercepta los eventos de rueda vertical de Windows y envía las correcciones mediante `SendInput`. La dirección se comparte entre todos los dispositivos que generan estos eventos, incluidos algunos paneles táctiles. El desplazamiento horizontal se mantiene intacto. Algunos juegos y aplicaciones con permisos elevados pueden ignorar los giros simulados.

El procesamiento es local. El programa no realiza conexiones de red. Con `--stats` puedes solicitar un informe en `%LOCALAPPDATA%\NotchGlide\stats.txt`. Los contadores se reinician al arrancar el programa. Para informar de un fallo, incluye el modelo del ratón, la versión de Windows, los ajustes y un ejemplo de los giros recibidos y esperados.

## Desinstalación

Ejecuta el comando desde la carpeta extraída del ZIP. Elimina el inicio automático, la copia instalada, los ajustes y los archivos de diagnóstico. Guarda una copia de la configuración si quieres conservarla.

```powershell
.\NotchGlide.exe --uninstall
```

## Compilación

Usa Rust estable con MSVC y las herramientas de compilación de C++ de Visual Studio con Windows SDK en Windows x64.

```powershell
cargo fmt --check
cargo test --locked
cargo build --release --locked
```

El ejecutable se genera en `target\release\NotchGlide.exe`. El algoritmo y sus pruebas están en [src/filter.rs](src/filter.rs).


La prueba `readme_example` reproduce los cinco pasos del ejemplo. La prueba `classic_matches_original_for_all_short_patterns` recorre 65 536 secuencias sintéticas de ocho giros con pausas de 499 y 500 ms. Verifican las reglas del algoritmo. La tasa de acierto con una rueda física depende de su avería.
