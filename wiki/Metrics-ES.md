# Métricas, sensores personalizados y opciones avanzadas

[Inicio](Home) · [Primeros pasos](Guide-ES) · [Proyectos y temas](Themes-ES) · [Pantallas y ajustes](Screens-ES) · [English](Metrics-EN) · [Français](Metrics-FR) · [Deutsch](Metrics-DE) · **Español**

Turing Screen Design incluye **30 métricas integradas** compatibles con Turing Smart Screen Python 3.10.0, soporte para **sensores personalizados (`CUSTOM`)** y **Opciones avanzadas** por tipo de bloque.

## Métricas integradas (30)

La tabla muestra la pestaña de la cinta, la ruta `STATS` exportada en `theme.yaml` (y el campo de texto por defecto cuando corresponde), los estilos compatibles y si el escenario **En vivo (Linux)** lee valores reales de `/proc`, `sysfs`/`hwmon`, el disco `/` o el reloj local.

### CPU y GPU

| Grupo | Métrica | Ruta `STATS` | Estilos compatibles | En vivo (Linux) |
| --- | --- | --- | --- | --- |
| Procesador | **CPU** | `CPU / PERCENTAGE` | Valor, Barra, Círculo, Historial | Sí (`/proc/stat`) |
| Procesador | **Frec. CPU** | `CPU / FREQUENCY` | Valor, Barra, Historial | Sí (`cpufreq` / `/proc/cpuinfo`) |
| Procesador | **Temp. CPU** | `CPU / TEMPERATURE` | Valor, Barra, Círculo, Historial | Sí (`hwmon` / `thermal_zone0`) |
| Procesador | **Vent. CPU** | `CPU / FAN_SPEED` | Valor, Barra, Círculo, Historial | Simulado |
| Tarjeta gráfica | **GPU** | `GPU / PERCENTAGE` | Valor, Barra, Círculo, Historial | Simulado |
| Tarjeta gráfica | **VRAM usada** | `GPU / MEMORY_USED` | Valor | Simulado |
| Tarjeta gráfica | **VRAM %** | `GPU / MEMORY_PERCENT` | Valor, Barra, Círculo, Historial | Simulado |
| Tarjeta gráfica | **Temp. GPU** | `GPU / TEMPERATURE` | Valor, Barra, Círculo, Historial | Sí (`hwmon`: `amdgpu`/`nouveau`/`radeon`) |
| Tarjeta gráfica | **Vent. GPU** | `GPU / FAN_SPEED` | Valor, Barra, Círculo, Historial | Simulado |
| Tarjeta gráfica | **FPS GPU** | `GPU / FPS` | Valor, Barra, Historial | Simulado |

### Memoria y disco

| Grupo | Métrica | Ruta `STATS` | Estilos compatibles | En vivo (Linux) |
| --- | --- | --- | --- | --- |
| Memoria | **RAM** | `MEMORY / VIRTUAL` (`PERCENT_TEXT`) | Valor, Barra, Círculo, Historial | Sí (`/proc/meminfo`) |
| Memoria | **RAM usada** | `MEMORY / VIRTUAL` (`USED`) | Valor | Sí (`/proc/meminfo`) |
| Memoria | **RAM libre** | `MEMORY / VIRTUAL` (`FREE`) | Valor | Sí (`/proc/meminfo`) |
| Memoria | **RAM total** | `MEMORY / VIRTUAL` (`TOTAL`) | Valor | Sí (`/proc/meminfo`) |
| Memoria | **Swap %** | `MEMORY / SWAP` (`PERCENT_TEXT`) | Valor, Barra, Círculo, Historial | Sí (`/proc/meminfo`) |
| Memoria | **Swap usado** | `MEMORY / SWAP` (`USED`) | Valor | Sí (`/proc/meminfo`) |
| Memoria | **Swap libre** | `MEMORY / SWAP` (`FREE`) | Valor | Sí (`/proc/meminfo`) |
| Memoria | **Swap total** | `MEMORY / SWAP` (`TOTAL`) | Valor | Sí (`/proc/meminfo`) |
| Disco | **Disco %** | `DISK / USED` (`PERCENT_TEXT`) | Valor, Barra, Círculo, Historial | Sí (sistema `/`) |
| Disco | **Disco usado** | `DISK / USED` (`TEXT`) | Valor | Sí (sistema `/`) |
| Disco | **Disco libre** | `DISK / FREE` (`TEXT`) | Valor | Sí (sistema `/`) |
| Disco | **Disco total** | `DISK / TOTAL` (`TEXT`) | Valor | Sí (sistema `/`) |

### Red

| Grupo | Métrica | Ruta `STATS` | Estilos compatibles | En vivo (Linux) |
| --- | --- | --- | --- | --- |
| Ethernet | **Ethernet ↓** | `NET / ETH / DOWNLOAD` | Valor, Historial | Sí (`/proc/net/dev`) |
| Ethernet | **Ethernet ↑** | `NET / ETH / UPLOAD` | Valor, Historial | Sí (`/proc/net/dev`) |
| Ethernet | **Ping** | `NET / PING` | Valor, Historial | Simulado |
| Wi-Fi | **Wi-Fi ↓** | `NET / WLO / DOWNLOAD` | Valor, Historial | Sí (`/proc/net/dev`) |
| Wi-Fi | **Wi-Fi ↑** | `NET / WLO / UPLOAD` | Valor, Historial | Sí (`/proc/net/dev`) |

### Fecha y hora

| Grupo | Métrica | Ruta `STATS` | Estilos compatibles | En vivo (Linux) |
| --- | --- | --- | --- | --- |
| Reloj | **Fecha** | `DATE / DAY` | Valor | Sí (reloj local) |
| Reloj | **Hora** | `DATE / HOUR` | Valor | Sí (reloj local) |
| Sistema | **Tiempo activo** | `UPTIME / FORMATTED` | Valor | Sí (`/proc/uptime`) |

## Sensores personalizados (`CUSTOM`)

En **Fecha y hora → Sensor personalizado**, inserta un bloque para mostrar datos proporcionados por un script propio en Turing Smart Screen Python.

- **Nombre del sensor (CUSTOM)**: identificador escrito en `STATS / CUSTOM / <nombre>` dentro de `theme.yaml`.
- **Valor de ejemplo**: texto mostrado en el lienzo durante la edición y la vista previa.
- **Estilos compatibles**: **Valor**, **Barra**, **Círculo** e **Historial**, con las mismas opciones tipográficas, de color y avanzadas que las métricas integradas.
- Los sensores personalizados se conservan fielmente al importar un `theme.yaml` o reabrir un `.turing-project`.

## Opciones avanzadas por tipo de bloque

Despliega **Opciones avanzadas** en **Ajustes del bloque** para ajustar al detalle cómo se dibuja y exporta cada elemento.

| Tipo de bloque | Opción | Descripción |
| --- | --- | --- |
| Métrica (común) | **Mostrar unidad** | Muestra u oculta la unidad (`%`, `°C`, `GHz`, …) |
| Métrica (común) | **Intervalo (s)** | Frecuencia de actualización escrita en `INTERVAL` |
| Métrica (común) | **Valor mín.** / **Valor máx.** | Límites de escala para barras, indicadores e historial |
| Métrica (común) | **Texto de la etiqueta** | Sustituye la etiqueta mostrada junto a la métrica |
| Métrica (común) | **Color de la etiqueta** | Color RGB independiente para la etiqueta |
| Métrica (común) | **Fondo del bloque** | Color RGB de relleno detrás del bloque |
| Barra | **Contorno de barra** | Activa u oculta el borde de la barra de progreso |
| Barra | **Color de pista** | Color RGB de la zona vacía de la barra |
| Reloj / Fecha | **Formato** | Cadena de formato personalizada para fecha u hora |
| Indicador radial | **Ángulo inicial** / **Ángulo final** | Ángulos del arco en grados (ej. `135°` a `45°` para 270°) |
| Indicador radial | **Sentido horario** | Dirección de avance del arco |
| Indicador radial | **Grosor de arco** | Ancho del trazo del anillo |
| Indicador radial | **Mostrar valor** | Muestra u oculta el valor numérico central |
| Indicador radial | **Mostrar pista** | Muestra u oculta el anillo de fondo |
| Gráfico histórico | **Puntos del historial** | Número de muestras conservadas (`HISTORY_SIZE`) |
| Gráfico histórico | **Escala automática** | Ajusta automáticamente el eje vertical |
| Gráfico histórico | **Grosor de línea** | Grosor de la curva (`LINE_WIDTH`) |
| Gráfico histórico | **Mostrar ejes** / **Color de ejes** | Activa los ejes y define su color RGB |
| Formas (pestaña **Dibujo**) | **Relleno** | Rellena la forma o dibuja solo su contorno |
| Formas (pestaña **Dibujo**) | **Grosor (px)** | Grosor del contorno o la línea (**1–64 px**) |
| Formas (pestaña **Dibujo**) | **Opacidad (%)** | Transparencia de la forma (**0–100 %**) |
| Formas (pestaña **Dibujo**) | **Radio (px)** | Radio de esquina para tarjetas y rectángulos redondeados |

Continúa con [Proyectos, importación y exportación](Themes-ES) o [Pantallas y ajustes](Screens-ES).
