# Pantallas y ajustes

[Inicio](Home) · [Primeros pasos](Guide-ES) · [Métricas y opciones](Metrics-ES) · [Proyectos y temas](Themes-ES) · [English](Screens-EN) · [Français](Screens-FR) · [Deutsch](Screens-DE) · **Español**

## Perfiles de pantalla

Usa **Vista → Pantalla** en la cinta para elegir el tamaño de la pantalla y alternar entre **Vertical** y **Horizontal** en el proyecto abierto. La cabecera muestra la resolución activa en píxeles. Cuando cambian las dimensiones del lienzo, el editor ajusta el tamaño y la posición de los elementos y conserva las proporciones del fondo. La tabla muestra las dimensiones del tema exportado en píxeles. [Tamaños de pantalla en Turing Smart Screen Python 3.10.0](https://raw.githubusercontent.com/mathoudebine/turing-smart-screen-python/3.10.0/library/display.py)

| Pantalla | Vertical | Horizontal |
| --- | ---: | ---: |
| 0,96″ (WeAct) | 80 × 160 | 160 × 80 |
| 2,1″ (redonda) | 480 × 480 | 480 × 480 |
| 2,8″ (redonda) | 480 × 480 | 480 × 480 |
| 3,5″ | 320 × 480 | 480 × 320 |
| 4,6″ | 320 × 960 | 960 × 320 |
| 5″ | 480 × 800 | 800 × 480 |
| 5,2″ | 720 × 1280 | 1280 × 720 |
| 8″ | 800 × 1280 | 1280 × 800 |
| 8,8″ | 480 × 1920 | 1920 × 480 |
| 9,2″ | 480 × 1920 | 1920 × 480 |
| 12,3″ | 720 × 1920 | 1920 × 720 |

- **Pantallas redondas**. La vista previa oculta las esquinas y **Comprobación del tema** avisa si hay elementos fuera del área circular visible. La exportación conserva la imagen completa de 480 × 480 px.
- **Pantalla de 9,2″**. En horizontal, la vista previa muestra el área visible de 1920 × 462 px y **Comprobación del tema** avisa si hay elementos fuera de esa zona. El tema se exporta a 1920 × 480 px y Turing Smart Screen Python lo recorta al mostrarlo. [Notas de la versión 3.10.0 de Turing Smart Screen Python](https://github.com/mathoudebine/turing-smart-screen-python/releases/tag/3.10.0)

## Ajustes y valores predeterminados

En la pestaña **Archivo** puedes cambiar rápidamente la paleta desde **Colores** (**Arcilla**, **Salvia**, **Pizarra**) o abrir los **Ajustes**. Allí puedes configurar:

- **Tema de color** (**Arcilla**, **Salvia**, **Pizarra**) e **idioma** (español, inglés, francés, alemán o **Idioma del sistema**, con inglés como respaldo). El idioma elegido manualmente se aplica al reiniciar.
- **Tamaño de pantalla** y **orientación** para proyectos nuevos (valores iniciales: **3,5″** y **Vertical**). Cada proyecto existente conserva su perfil.
- **Fuente predeterminada** (con vista previa **Ejemplo** en vivo), **tamaño de fuente predeterminado** (1–128 px; **16 px** por defecto) y **color predeterminado** aplicados a los nuevos bloques y formas.
- **Carpeta de Turing Smart Screen Python** (usada por **Archivo → Instalar y probar** para exportar a `res/themes`, actualizar `config.yaml` y reiniciar el servicio o abrir `theme-editor.py`).

Los ajustes se guardan en `$XDG_CONFIG_HOME/turing-screen-design/settings.ini` (`~/.config/turing-screen-design/settings.ini` en Linux), que también conserva las preferencias de **Cuadrícula** (`GridVisible`, `GridSnap`, `GridStep`) y los **proyectos recientes** (`[Recent]`, hasta 8 entradas).

## Acerca de y actualizaciones

Pulsa **Acerca de** en la esquina superior derecha de la barra de acceso rápido de la cinta para ver la versión instalada, la última versión en GitHub, el enlace al repositorio y la compatibilidad (`Turing Smart Screen Python 3.10.0`). Usa **Comprobar de nuevo** para actualizar el estado manualmente.

El editor comprueba GitHub automáticamente al iniciarse. Cuando hay una versión más reciente, aparece un punto indicador en el botón **Acerca de** y un aviso ocultable con el enlace **Ver versión**.
