# Primeros pasos y uso del lienzo

[Inicio](Home) · [English](Guide-EN) · [Français](Guide-FR) · [Deutsch](Guide-DE) · **Español** · [Métricas y opciones](Metrics-ES)

## Ejecutar en Linux

Instala Rust 1.92 o posterior, `pkg-config` y los archivos de desarrollo de GTK4 (GTK 4.6 o posterior). Ejecuta este comando desde la raíz del repositorio de la aplicación.

```sh
cargo run --locked
```

También puedes pasar un archivo `.turing-project`, un archivo `theme.yaml` o una carpeta de tema como argumento, o abrirlos directamente desde el gestor de archivos.

## Crear la primera composición

La barra superior usa una cinta contraíble de 10 pestañas (**Archivo**, **Inicio**, **Vista**, **Organizar**, **Esenciales**, **CPU y GPU**, **Memoria y disco**, **Red**, **Fecha y hora** y **Dibujo**). El botón con flecha arriba a la derecha la contrae o expande. En la barra de acceso rápido contigua siempre tienes a mano **Guardar**, **Deshacer**, **Rehacer**, **Escenario de vista previa** (durante la vista previa), **Vista previa** y **Acerca de**. La cabecera muestra el nombre del proyecto junto con el indicador **(Modificado)** cuando hay cambios sin guardar.

![Área de trabajo de Turing Screen Design con la cinta Esenciales, el lienzo y el panel Capas](images/guide-workspace.png)

### Empezar rápido desde una plantilla

Abre **Archivo → Plantillas…** para elegir una de las 5 plantillas listas para usar (todas superan la comprobación de exportación sin avisos):

- **Compacto Moderno (3,5″ vertical)**: fondo degradado con tarjetas redondeadas y reloj.
- **Escritorio Oscuro (3,5″ horizontal)**: indicadores de 270° para CPU/GPU con barras RAM/Disco.
- **Panel completo (5″ horizontal)**: gráficos históricos, temperaturas, VRAM, red y reloj.
- **Dial circular (2,1″ / 2,8″ redondo)**: indicador circular adaptado a pantallas redondas.
- **Barra panorámica (9,2″ horizontal)**: diseño panorámico ajustado a 1920 × 462 px.

### Composición paso a paso

1. Ve a **Vista → Pantalla** para elegir el [tamaño y la orientación de la pantalla](Screens-ES). La cabecera muestra la resolución activa en píxeles.
2. Suelta un PNG o un JPEG en el lienzo, o pulsa **Fondo** en **Inicio** o **Esenciales** para abrir una imagen. En **Vista → Estilo de fondo**, elige un fondo **Sólido**, **Degradado lineal** (con ángulo) o **Degradado radial**, y ajusta **Oscurecer (%)** o **Desenfoque (px)** para mejorar la legibilidad.
3. Haz clic en una casilla para insertar el bloque en el centro del lienzo o arrástrala al lugar deseado. **Esenciales** reúne las mediciones habituales, **Texto** y **Añadir imagen** (capas PNG, JPEG y SVG); en **CPU y GPU**, **Memoria y disco**, **Red** y **Fecha y hora** encontrarás las **30 métricas integradas** y **Sensor personalizado** (`CUSTOM`). Consulta [Métricas y opciones](Metrics-ES) para ver la referencia completa.
4. En la pestaña **Dibujo**, inserta **Formas** vectoriales (**Cuadrado**, **Círculo**, **Línea**) con **Relleno**, **Grosor (px)** (1–64 px), **Opacidad (%)**, **Radio (px)**, 12 muestras de color o color RGB personalizado, además de capas **Añadir imagen**.
5. Selecciona un bloque (o varios a la vez para editarlos en lote) y personalízalo en **Ajustes del bloque** a la derecha:
   - **Texto de la etiqueta**: edita el texto directamente y pulsa **Aplicar** (también puedes soltar un `.txt` UTF-8 sobre el lienzo para crear una etiqueta o sobre una existente para reemplazar su texto).
   - **Estilo**: elige un estilo compatible (**Valor**, **Barra**, **Círculo** o **Historial**) para bloques de medición.
   - **Fuente**: busca entre las 38 fuentes integradas de Turing Smart Screen Python (Roboto Mono, Roboto, JetBrains Mono, GeForce, Generale Mono, Racespace, Cubic 11, Boutique Bitmap, Fusion Pixel, GlowSans SC y Source Han Sans) con vista previa **Ejemplo**. Las fuentes personalizadas de temas importados se conservan.
   - **Tamaño (px)**: deja **Auto** activo para ajustarlo al bloque o desactívalo para indicar un tamaño fijo de **1 a 128 px**.
   - **Anclaje del texto**: elige **Horizontal** (**Izquierda**, **Centrado**, **Derecha**) y **Vertical** (**Arriba**, **Medio**, **Abajo**) entre las 9 posiciones.
   - **Color**, **Paleta del fondo** y cuentagotas: elige cualquier color RGB, pulsa uno de los hasta 5 colores dominantes extraídos automáticamente del fondo o usa el cuentagotas para tomar un color del lienzo (**Esc** cancela).
   - **Mostrar fondo del bloque** y **Mostrar etiqueta de medición**: actívalos o desactívalos cuando estén disponibles.
   - **Opciones avanzadas**: despliega esta sección para ajustar opciones por bloque (unidad, intervalo, mín./máx., contorno y color de pista de barra, formato de reloj, ángulos/grosor/sentido radial, puntos de historial/escala automática/ejes, etc. — ver [Métricas y opciones](Metrics-ES)).
6. Si lo prefieres, despliega **Arrastrar estilos y colores** bajo **Ajustes del bloque** para soltar estilos o muestras de color directamente sobre un bloque.

![Panel Ajustes del bloque para una medición seleccionada](images/guide-block-settings.png)

## Posición, cuadrícula, portapapeles y capas

- Arrastra sobre una zona vacía del lienzo para trazar un **rectángulo de selección** múltiple, o usa **Ctrl + clic**. La cabecera indica el número de bloques seleccionados.
- Arrastra un elemento para moverlo. Usa el tirador azul para cambiar su tamaño o introduce los valores de **X**, **Y**, **Anchura** y **Altura** en **Geometría (px)**. Pulsa **Intro** o sal del campo para aplicar; pulsa **Esc** para cancelar. El candado vincula la anchura y la altura para conservar las proporciones.
- En **Vista → Cuadrícula**, activa **Mostrar cuadrícula** y **Ajustar** y elige el **Paso de cuadrícula** (**4**, **8**, **10** o **16 px**).
- En **Inicio**, usa **Copiar**, **Pegar**, **Copiar estilo** y **Pegar estilo**.
- En **Organizar** (o **Inicio → Disposición**), **Alinear** e **Igualar tamaño** toman el último elemento seleccionado como referencia, y **Distribuir** iguala el espacio entre al menos tres elementos en el eje elegido.
- Elige **Agrupar** para unir la selección (y **Desagrupar** para separarla). Arrastra un miembro para mover el grupo y usa el tirador del marco para redimensionarlo. El proyecto guarda los grupos y el estado de su candado.
- En **Capas**, los grupos aparecen como ramas contraíbles con una flecha. Cada fila incluye botones **Ocultar / Mostrar capa** (ojo) y **Bloquear / Desbloquear capa** (candado). Haz doble clic en el nombre de una capa o grupo para renombrarlo en línea (1–80 caracteres imprimibles; **Intro** confirma, **Esc** cancela). Arrastra las filas para reordenarlas, suelta un elemento sobre otro para crear o unirte a un grupo, suéltalo dentro de un grupo, sobre **Soltar fuera del grupo** para extraerlo, o en la zona de eliminación para quitar una capa o grupo entero.

![Pestaña Organizar con un grupo seleccionado en el lienzo y en Capas](images/guide-arrange-layers.png)

## Vista previa e inspección del lienzo

- Activa o desactiva **Contornos** en **Vista** para mostrar u ocultar los contornos discontinuos de los objetos no seleccionados al editar.
- Pulsa **Vista previa** en la barra de acceso rápido, **Inicio** o **Vista** para ocultar las guías de edición y el inspector. Cambia **Escenario de vista previa** entre **En reposo**, **Bajo carga**, **Valores máximos** y **En vivo (Linux)** (que lee datos reales de CPU, frecuencia, temperatura, RAM, swap, disco, red, tiempo activo y reloj en Linux). Pulsa **Volver a la edición** para regresar.
- Revisa **Comprobación del tema** en la cabecera (**Tema listo**, **Tema vacío**, **1 problema** o el número de problemas). Al pulsar una incidencia se seleccionan y centran los elementos afectados en el lienzo.

![Modo Vista previa simulada mostrando el escenario Bajo carga sin guías de edición](images/guide-preview.png)

## Atajos del lienzo

| Acción | Atajo |
| --- | --- |
| Mover la selección 1 px | Teclas de flecha |
| Mover la selección 10 px | Mayús + teclas de flecha |
| Copiar / Cortar / Pegar selección | Ctrl + C / Ctrl + X / Ctrl + V |
| Copiar / Pegar estilo del bloque | Ctrl + Mayús + C / Ctrl + Mayús + V |
| Duplicar los bloques o grupos seleccionados | Ctrl + D |
| Eliminar la selección | Supr |
| Guardar / Guardar como… | Ctrl + S / Ctrl + Mayús + S |
| Deshacer / Rehacer | Ctrl + Z / Ctrl + Mayús + Z (o Ctrl + Y) |
| Hacer zoom alrededor del puntero | Ctrl + rueda del ratón |
| Desplazar la vista ampliada | Mantener Espacio y arrastrar |
| Cancelar cuentagotas o edición de campo | Esc |

Los controles de zoom (**−**, porcentaje, **+** y **Ajustar**) están en **Inicio** y **Vista**. Continúa con [Proyectos, importación y exportación](Themes-ES).
