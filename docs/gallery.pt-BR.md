# A galeria pública

[In English](gallery.md)

<https://protobench.3dneweraai.com/gallery/> mostra o que as pessoas fizeram com
o Protobench. Cada projeto aparece com a imagem, o nome, de quem é, a placa e os
componentes. Dá para filtrar por componente e por placa, e ordenar pelos mais
novos ou pelas estrelas que têm no GitHub. **Abrir** leva à [página do
projeto](project-page.md) (em inglês), onde ele roda, e **Fazer a minha** oferece
uma cópia num repositório seu.

O que é nosso vem marcado, "Do Protobench": os exemplos que já vêm com ele e os
projetos da nossa própria conta.

## Quem está nela

Só quem disse sim. Um projeto não entra na galeria só por ser público no GitHub. A
janela pergunta, no painel do GitHub, e até você ligar a resposta é não.

- **Para entrar**: ligue **Mostrar na galeria pública**, quando o projeto já
  estiver no seu GitHub. Ele aparece em cerca de duas horas. Uma cópia que alguém
  faça dele não entra por causa disso, nem o seu próximo projeto.
- **Para sair**: desligue, desvincule o projeto, deixe o repositório privado ou
  apague-o. Ele some também em cerca de duas horas. Não guardamos cópia de projeto nenhum: o que a
  galeria tem dele é uma linha de uma lista, refeita a cada vez.
- **No máximo 24 projetos de cada conta**, os mais novos.

A resposta fica no GitHub e em nenhum outro lugar, como um tópico a mais do
repositório, `protobench-gallery`. Dá para pôr e tirar por lá também, ao lado de
"About" na página do repositório, e a janela mostra como está cada vez que o
painel é aberto.

## O que ela mostra de você

O nome da sua conta no GitHub e, do projeto, o endereço, o nome, a descrição do
repositório, a imagem, a placa e os componentes, quantas estrelas ele tem e o dia
em que o repositório foi criado. Tudo isso já era público no GitHub. O `author`
escrito no arquivo não aparece, porque pode ser um nome que não está dito em
nenhum outro lugar.

Quem olha a galeria não é contado. As imagens vêm do GitHub, que vê o endereço de
internet de quem as pede, como qualquer site, e não é informado da página em que
elas estão.

## Algo está errado com um deles

Cada cartão tem **Denunciar**, que abre uma issue no nosso repositório com o
endereço do projeto já escrito. Nada é publicado até você publicar, e a partir
daí qualquer pessoa pode ler. Para o que quebra as regras do GitHub, há também
"Report repository" na página do repositório.

Não conferimos cada projeto antes de ele aparecer. Um que não devia estar lá
entra em `scripts/gallery-blocked.json`, sozinho ou com todos os do mesmo dono, e
some quando o site é construído de novo, alguns minutos depois:

```json
{ "owners": ["mallory"], "repositories": ["ada/not-this-one"] }
```

## Como ela é feita

Não há servidor, e nada fica armazenado. O site é construído quando algo chega à
`main` e a cada duas horas, por `.github/workflows/site.yml`, e ali o
`scripts/gallery.mjs` pergunta à busca do GitHub quais repositórios têm o tópico e
escreve um arquivo do site, `gallery/gallery.json`.

- **Uma pergunta traz cinquenta projetos**, cada um com o seu `project.json`,
  assinada com o token que o GitHub dá a todo workflow. Mil projetos são vinte
  perguntas, das milhares por hora que existem. Quem abre a galeria não pergunta
  nada à API do GitHub.
- **Quem lê um projeto ali é quem o lê na página**, `crates/page`: um que não abre
  não é listado. Cada um tem cinco segundos.
- **A busca do GitHub dá no máximo mil.** Passando disso, a construção avisa, e os
  listados são os que mudaram por último.
- **Quando o GitHub não responde**, a última lista vale por um dia, sem quem foi
  bloqueado desde então. Depois disso, só os nossos exemplos aparecem.
- **Os nossos** estão em `scripts/gallery-ours.json`. Um exemplo abre na janela
  com `?example=crossing`.

## Não se confia no que estranhos escreveram

- **Todo texto é uma linha, cortada**, sem nada que inverta o texto em volta, e
  aparece como texto: não há `innerHTML` na página.
- **Nenhum endereço vem de um projeto.** A página monta cada um a partir do nome
  do repositório, quando ele é mesmo um nome de repositório.
- **A imagem vem só do `preview.png` do próprio projeto**, no endereço em que o
  GitHub o serve, quando é um PNG de no máximo 512 kB e 1.024 pixels de lado. Ela
  é pedida quando o cartão está prestes a ser visto.
- **Nada de um projeto roda** na galeria. Roda quando alguém o abre e aperta o
  play.
- **A página tem uma política própria** (`Content-Security-Policy`): scripts e
  estilos só dos próprios arquivos, e pedidos só a eles e a
  `raw.githubusercontent.com`.

O `scripts/gallery.test.mjs` faz a lista com um GitHub de mentira, e o
`scripts/gallery-test.mjs` abre a página no Chrome com um projeto hostil, um dono
bloqueado e uma lista que ninguém conferiu. Nenhum teste pergunta nada ao GitHub:

```sh
scripts/web.sh
node --test scripts/gallery.test.mjs
node scripts/gallery-test.mjs web-test-gallery
```
