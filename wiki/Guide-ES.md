# Primeros pasos y uso del lienzo

[Inicio](Home) · [English](Guide-EN) · [Français](Guide-FR) · [Deutsch](Guide-DE) · **Español**

## Ejecutar en Linux

Instala Rust 1.92 o posterior, `pkg-config` y los archivos de desarrollo de GTK4 (GTK 4.6 o posterior). Ejecuta este comando desde la raíz del repositorio de la aplicación.

```sh
cargo run --locked
```

También puedes pasar un archivo `.turing-project`, un archivo `theme.yaml` o una carpeta de tema como argumento, o abrirlos directamente desde el gestor de archivos.

## Crear la primera composición

La barra superior usa una cinta contraíble con pestañas (**Archivo**, **Inicio**, **Vista**, **Organizar**, **Esenciales**, **CPU y GPU**, **Memoria y disco**, **Red** y **Fecha y hora**). El botón con flecha arriba a la derecha la contrae o expande. En la barra de acceso rápido contigua siempre tienes a mano **Deshacer**, **Escenario de vista previa** (durante la vista previa), **Vista previa** y **Acerca de**.

1. Ve a **Vista → Pantalla** para elegir el [tamaño y la orientación de la pantalla](Screens-ES). La cabecera muestra la resolución activa en píxeles.
2. Suelta un PNG o un JPEG en el lienzo, o pulsa **Fondo** en **Inicio** o **Esenciales** para abrir una imagen.
3. Haz clic en una casilla para insertar el bloque en el centro del lienzo o arrástrala al lugar deseado. **Esenciales** reúne las mediciones habituales y **Texto**; en **CPU y GPU**, **Memoria y disco**, **Red** y **Fecha y hora** encontrarás las 23 mediciones (incluida **VRAM usada** en **Tarjeta gráfica**).
4. Selecciona un bloque para personalizarlo en **Ajustes del bloque** a la derecha:
   - **Texto de la etiqueta**: edita el texto directamente y pulsa **Aplicar** (también puedes soltar un `.txt` UTF-8 sobre el lienzo para crear una etiqueta o sobre una existente para reemplazar su texto).
   - **Estilo**: elige un estilo compatible (**Valor**, **Barra**, **Círculo** o **Historial**) para bloques de medición.
   - **Fuente**: busca entre las 38 fuentes integradas de Turing Smart Screen Python (Roboto Mono, Roboto, JetBrains Mono, GeForce, Generale Mono, Racespace, Cubic 11, Boutique Bitmap, Fusion Pixel, GlowSans SC y Source Han Sans). Las fuentes personalizadas de temas importados se conservan.
   - **Tamaño (px)**: deja **Auto** activo para ajustarlo al bloque o desactívalo para indicar un tamaño fijo de **1 a 128 px**.
   - **Anclaje del texto**: elige **Horizontal** (**Izquierda**, **Centrado**, **Derecha**) y **Vertical** (**Arriba**, **Medio**, **Abajo**) entre las 9 posiciones.
   - **Color**: elige cualquier color RGB.
   - **Mostrar fondo del bloque** y **Mostrar etiqueta de medición**: actívalos o desactívalos cuando estén disponibles.
5. Si lo prefieres, despliega **Arrastrar estilos y colores** bajo **Ajustes del bloque** para soltar estilos o una de las 5 muestras de color directamente sobre un bloque.

## Colocar, agrupar y gestionar capas

- Arrastra un elemento para moverlo. Usa el tirador azul para cambiar su tamaño o introduce los valores de **X**, **Y**, **Anchura** y **Altura** en **Geometría (px)**. Pulsa **Intro** o sal del campo para aplicar; pulsa **Esc** para cancelar. El candado vincula la anchura y la altura para conservar las proporciones.
- Usa **Ctrl + clic** para seleccionar varios elementos. En **Organizar** (o **Inicio → Disposición**), **Alinear** e **Igualar tamaño** toman el último elemento seleccionado como referencia, y **Distribuir** iguala el espacio entre al menos tres elementos en el eje elegido.
- Elige **Agrupar** para unir la selección (y **Desagrupar** para separarla). Arrastra un miembro para mover el grupo y usa el tirador del marco para redimensionarlo. El proyecto guarda los grupos y el estado de su candado.
- En **Capas**, los grupos aparecen como ramas contraíbles con una flecha. Haz doble clic en el nombre de una capa o grupo para renombrarlo en línea (1–80 caracteres imprimibles; **Intro** confirma, **Esc** cancela). Arrastra las filas para reordenarlas, suelta un elemento sobre otro para crear o unirte a un grupo, suéltalo dentro de un grupo, sobre **Soltar fuera del grupo** para extraerlo, o en la zona de eliminación para quitar una capa o grupo entero.

## Vista previa e inspección del lienzo

- Activa o desactiva **Contornos** en **Vista** para mostrar u ocultar los contornos discontinuos de los objetos no seleccionados al editar.
- Pulsa **Vista previa** en la barra de acceso rápido, **Inicio** o **Vista** para ocultar las guías de edición y el inspector. Cambia **Escenario de vista previa** entre **En reposo**, **Bajo carga** y **Valores máximos**. Pulsa **Volver a la edición** para regresar.
- Revisa **Comprobación del tema** en la cabecera (**Tema listo**, **Tema vacío**, **1 problema** o el número de problemas). Al pulsar una incidencia se seleccionan y centran los elementos afectados en el lienzo.

## Atajos del lienzo

| Acción | Atajo |
| --- | --- |
| Mover la selección 1 px | Teclas de flecha |
| Mover la selección 10 px | Mayús + teclas de flecha |
| Duplicar los bloques o grupos seleccionados | Ctrl + D |
| Eliminar la selección | Supr |
| Deshacer | Ctrl + Z |
| Hacer zoom alrededor del puntero | Ctrl + rueda del ratón |
| Desplazar la vista ampliada | Mantener Espacio y arrastrar |

Los controles de zoom (**−**, porcentaje, **+** y **Ajustar**) están en **Inicio** y **Vista**. Continúa con [Proyectos, importación y exportación](Themes-ES).
