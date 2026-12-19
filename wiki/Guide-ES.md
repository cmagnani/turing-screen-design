# Primeros pasos y uso del lienzo

[Inicio](Home) · [English](Guide-EN) · [Français](Guide-FR) · [Deutsch](Guide-DE) · **Español**

## Ejecutar en Linux

Instala Rust 1.92 o posterior, `pkg-config` y los archivos de desarrollo de GTK4 (GTK 4.6 o posterior). Ejecuta este comando desde la raíz del repositorio de la aplicación.

```sh
cargo run --locked
```

## Crear la primera composición

1. Elige el [tamaño y la orientación de la pantalla](Screens-ES) en las dos listas de la parte superior de la ventana.
2. Suelta un PNG o un JPEG en el lienzo. También puedes abrir la imagen con **Fondo** en la paleta inferior.
3. Arrastra un bloque **CPU** al lienzo. En el menú de categorías encontrarás frecuencia del procesador, temperaturas, velocidades de ventiladores, memoria, disco, red, fecha, hora y tiempo activo.
4. Desde **Apariencia**, arrastra un color o un estilo compatible (**Valor**, **Barra**, **Círculo** o **Historial**) sobre un bloque de medición. La vista previa muestra datos simulados.
5. Arrastra un bloque **Etiqueta** para colocar texto o suelta un archivo `.txt` en UTF-8 para crear una etiqueta personalizada. Suelta el archivo sobre una etiqueta existente para cambiar su texto.

## Colocar y agrupar elementos

- Arrastra un elemento para moverlo. Usa el tirador azul para cambiar su tamaño o introduce los valores de **X**, **Y**, **Anchura** y **Altura** en **Geometría (px)**. Pulsa **Intro** para aplicar cada valor. El candado vincula la anchura y la altura para conservar las proporciones.
- Usa **Ctrl + clic** para seleccionar varios elementos. **Alinear** e **Igualar tamaño** toman el último elemento seleccionado como referencia. **Distribuir** iguala el espacio entre al menos tres elementos en el eje elegido.
- Elige **Grupo → Agrupar** para unir la selección. Arrastra un miembro para mover el grupo y usa el tirador del marco para cambiar su tamaño. El proyecto guarda los grupos y el estado de su candado.
- Arrastra las filas de **Capas** para reordenarlas o llévalas a la zona de eliminación para quitarlas.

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

El nivel de zoom y el botón **Ajustar** están debajo del lienzo. Continúa con [Proyectos, importación y exportación](Themes-ES).
