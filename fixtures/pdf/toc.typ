// A table of contents set bigger than the body: dot leaders, three numbered levels, one
// entry whose title takes two lines, and a page break in the middle of the index.
#set page(paper: "a4", margin: 2.5cm)
#set text(font: "Libertinus Serif", size: 11pt, lang: "es")

#let entry(title, page) = block(below: 6pt)[
  #set text(size: 12pt)
  #title#box(width: 1fr, repeat[.])#page
]

= SUMARIO

#entry[1 Objeto del documento][3]
#entry[2 Antecedentes][3]
#entry[3 Tareas][4]
#entry[3.1 Preparación del huerto][4]
#entry[3.2 Riego y abonado][5]
#block(below: 6pt)[
  #set text(size: 12pt)
  #set par(leading: 6pt)
  4 Condiciones aplicables al cuidado de las plantas de temporada en el \
  jardín comunitario#box(width: 1fr, repeat[.])6
]

#pagebreak()

#entry[4.1 Horarios][7]
#entry[4.1.1 Verano][7]
#entry[4.1.2 Invierno][8]
#entry[5 Anexos][9]

#pagebreak()

= 1 Objeto del documento

Este documento describe cómo se organiza el cuidado de un pequeño jardín compartido
entre varias personas, con tareas repartidas a lo largo del año y un calendario sencillo
que cualquiera puede seguir sin experiencia previa.

= 2 Antecedentes

El jardín empezó con unas pocas macetas junto a la entrada y ha ido creciendo. Cada
temporada se apunta lo que ha funcionado para repetirlo y lo que no para cambiarlo.
