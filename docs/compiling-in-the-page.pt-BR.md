# Compilar na página

[In English](compiling-in-the-page.md)

Na página, sem nada instalado, você muda o código de um projeto, aperta
**Compilar** ou Ctrl+Enter, e o que escreveu roda na bancada. Vale para um
programa em C e para um sketch do Arduino, com as bibliotecas que vêm com o
Protobench. Como para tudo o que se monta na página, antes se conecta uma conta
do GitHub. Um de mais de um arquivo
tem todos [no texto único](program-files.pt-BR.md).

## Onde é compilado

No seu navegador. O compilador é o próprio avr-gcc, com seu montador e seu
ligador, compilado para WebAssembly. Ele roda separado da bancada, que continua
com o programa antigo até o novo ficar pronto. Seu código não é enviado a lugar
nenhum: não há servidor que compile, e portanto nenhum para pagar, para lotar
ou para invadir.

Na primeira vez a página busca o compilador no mesmo site: 8,4 MB para um
programa em C, 9,2 MB para um sketch, mais o que pesa cada biblioteca. O painel
diz quanto já veio. Nada disso vem antes de você compilar algo pela primeira
vez, ou marcar uma linha para o programa parar nela. O navegador guarda tudo
para as próximas visitas, até haver um mais novo.

Quanto demora, medido no Chrome com o blink e com um sketch que move um servo. É
o compilador sozinho, sem uma bancada desenhada ao lado: com ela, num computador
ocupado e sem placa de vídeo, a primeira vez levou de 2 a 14 s.

| | Primeira vez | Depois, C | Depois, sketch |
| --- | --- | --- | --- |
| Um computador de mesa, com o site ao lado | 1 a 6 s | 0,1 s | 0,2 s |
| Meio núcleo dele, e uma linha de 10 Mbit/s | 13 s | 1,5 s | 2,3 s |
| Um quarto de núcleo, e a mesma linha | 21 s | 2,8 s | 4 s |

Nessa linha, 7 a 8 s da primeira vez são o que se baixa.

Duas bibliotecas vêm de outro lugar. As licenças da NewPing e da LiquidCrystal
I2C não deixam outros as distribuírem, então seu navegador as busca em
`downloads.arduino.cc`, de onde a IDE do Arduino as busca, confere se são o que
deviam ser, e as compila. Só um sketch que inclui uma delas a pede, e a Arduino
vê então o pedido como qualquer site vê.

## O que ele diz

O que o avr-gcc recusa aparece nas linhas, com as palavras do compilador, e com
o que fazer na língua da página quando é algo comum. O programa que estava
rodando continua.

Se o compilador não puder ser buscado, a página diz isso, diz que nada foi
compilado e deixa o código como você escreveu. Compile de novo quando houver
conexão. Uma compilação que passa de um minuto é parada, e isso é dito: há
código que dá ao compilador um trabalho que não acaba.

## É igual ao de um computador?

Um programa em C é o que o avr-gcc 14.2.0, compilado do mesmo código-fonte para
um computador, faz com as mesmas opções e a mesma biblioteca C, 2.2.1. Um teste
compara todos os exemplos do repositório, até o último byte. O seu avr-gcc pode
ser outro, e escrever o mesmo programa com outras instruções: o do Debian 13 se
diz 14.2.0 e tem consertos posteriores, e 5 dos 16 exemplos saem diferentes lá.

Um sketch faz a mesma coisa e tem outros bytes. Num computador, o arduino-cli o
compila com o avr-gcc que a Arduino fornece, 7.3.0, e deixa o ligador otimizar
o programa inteiro mais uma vez. A página tem o mesmo núcleo do Arduino, 1.8.8,
e as mesmas versões das bibliotecas, compilados com o 14.2.0 e sem esse segundo
passo, então o programa fica um pouco maior. Os testes que rodam os sketches na
bancada passam com os dois.

Ela compila para dois chips: o ATmega328P, do Uno e do Nano, e o ATmega2560 do
Mega. O que já vem compilado para o segundo só chega a quem compila para ele.

O que não há aqui: biblioteca que não vem com o Protobench, mais de um arquivo e
qualquer outro chip.

## Quanto custa

Nada por mês. Os arquivos são parte do site, 26 MB dele no Cloudflare Pages, cujo
plano gratuito não cobra pelos arquivos que uma página busca. O maior tem 7,6 MB,
e cada um pode ter 25. Uma visita que não compila nada não busca nenhum deles. No navegador, ele ocupa uns 700 MB de memória enquanto
compila. Dois minutos depois da última compilação ele sai da memória, e a
próxima leva perto de um segundo a mais para trazê-lo de volta.

Um serviço que compilasse também funcionaria, e por isto não há um. Ele
precisaria de uma máquina sempre no ar, e compilar o que estranhos mandam pede
que rode fechado, com limites de tempo, de memória e de quantas vezes cada um
pode pedir. Custaria todo mês, pararia quando ela parasse, e leria o código de
todo mundo. O que pouparia é o primeiro download.

## De onde vem o compilador

O `tools/avr-web/Dockerfile` o faz a partir dos fontes do GCC 14.2.0, do
binutils 2.43.1, do GMP, do MPFR e do MPC em `ftp.gnu.org`, cada um pela sua
soma de verificação, sem mudar nada neles, e tira os cabeçalhos, a biblioteca C,
o núcleo do Arduino e as bibliotecas do contêiner de `tools/avr-tools`. O
workflow `browser-compiler.yml` o roda quando algo ali muda, testa o que saiu e
o guarda como um pré-lançamento deste repositório, chamado `browser-compiler-` e
um número. O `scripts/web.sh` busca o que `web/compiler/kept.js` nomeia, pela
soma de verificação, e o põe em `web/avr/`.

## As licenças

O GCC e o binutils estão sob a GPL, versão 3 ou posterior, e são programas
separados do Protobench, que só os executa, como faz num computador. A avr-libc
está sob uma licença BSD, o núcleo do Arduino sob a LGPL, e cada biblioteca sob
a sua. O `NOTICE.txt`, ao lado do compilador no site e nas notas do seu
pré-lançamento, nomeia cada um com a versão, a licença, o endereço dos fontes
exatos e a soma de verificação deles, e os textos das licenças estão ao lado.
Nada nos fontes é mudado, então não há modificações a fornecer: as opções com
que são compilados estão todas em `tools/avr-web`.

## Para mudá-lo

Mude o que está em `tools/avr-web`, ponha o número seguinte no `version` dali e
faça o merge. Uma biblioteca nova é uma linha em `tools/avr-tools/Dockerfile`, e
pede um número novo também. A página segue com o compilador que tinha até que,
com o pré-lançamento pronto, o `kept.js` receba o número e a soma de verificação
dele, que está nas suas notas.

```bash
scripts/web.sh                            # a página, com seu compilador
PROTOBENCH_NO_COMPILER=1 scripts/web.sh   # só a página: ela diz que não tem um
node --test scripts/compiler.test.mjs     # todos os exemplos e todos os sketches
node scripts/web-test.mjs web-test.png compiler   # mudar o blink no Chrome
```
