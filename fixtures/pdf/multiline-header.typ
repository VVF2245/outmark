// Synthetic page with a table whose header cells take one to four lines (invented data).
// Typst writes the table cell by cell, so the header lines come column by column: the
// reader sees "Puesto Horas", "previstas", "Factor Horas", "base", "previstas", "totales".
#set page(paper: "a4", margin: 2.5cm)
#set text(font: "Libertinus Serif", size: 10pt, lang: "es")
#set par(justify: true)

= Reparto de horas

El equipo del proyecto se reparte las horas según el puesto. La tabla recoge las horas
previstas de cada puesto y el factor que las convierte en horas base:

#table(
  columns: (auto, 3cm, 2.5cm, 3cm),
  inset: 5pt,
  align: (left, right, right, right),
  table.header(
    [Puesto],
    align(center)[Horas \ previstas],
    align(center)[Factor],
    align(center)[Horas \ base \ previstas \ totales],
  ),
  [COORDINACIÓN DEL EQUIPO], [120,00], [1,50], [180,00],
  [DISEÑO DE PANTALLAS], [300,00], [1,20], [360,00],
  [PROGRAMACIÓN], [900,00], [1,00], [900,00],
  [PRUEBAS], [200,00], [1,10], [220,00],
  [DOCUMENTACIÓN], [80,00], [0,90], [72,00],
)

Las horas base sirven para comparar el trabajo de puestos distintos con una misma medida.
