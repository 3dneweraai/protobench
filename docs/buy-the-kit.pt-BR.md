# O kit em um clique

[English](buy-the-kit.md) | **Português**

De qualquer projeto, um clique abre uma loja com o que é preciso para montá-lo em
uma mesa de verdade já no carrinho: a placa, a protoboard, cada componente na
quantidade certa e os fios jumper. Você confere o carrinho e paga lá. O Protobench
não vende nada, não entra em conta nenhuma e nunca conclui uma compra.

## Como chegar lá

- **Na janela:** o carrinho na barra do título, ou a tecla B, abre a [lista de
  compras](shopping-list.md). Clique no que você já tem e depois em `Comprar o kit`:
  a nossa página abre com o resto, e o botão dela enche o carrinho.
- **Na página de um projeto:** `Comprar o kit`, ao lado do nome, leva ao kit, e o
  botão de lá abre a loja.
- **Com um assistente:** a ferramenta [`shopping`](tools/shopping.md) responde o
  endereço da nossa página com a lista, em `kit`.

## O que aparece

- **O kit inteiro**, cada coisa com a quantidade. `Já tenho` tira uma delas, e fica
  lembrado.
- **As lojas** da sua região. A que você escolher fica lembrada, em cada região.
- **Mais ou menos quanto custa**, quando se conhecem [os
  preços](shopping-list.md#what-it-costs).
- **O que vai no carrinho**, nos pacotes que a loja vende: 21 fios jumper são um
  pacote de 40.
- **O que não vai**: o que a loja não tem é dito, com um link para procurar.

A loja que estiver sem alguma coisa a deixa fora do carrinho, e avisa lá. Em
algumas, o kit entra no lugar do que já estava no seu carrinho.

**Algumas lojas não têm link que enche o carrinho.** A página diz isso, e o botão
abre a página de cada coisa, uma por vez, em ordem. Nada abre sem o seu clique.

## A tabela

O que cada loja vende fica em `links.json`, junto com [os
links](shopping-list.md#links-to-the-stores), e muda sem versão nova:

```json
{
  "stores": {
    "uma-loja": {
      "name": "Uma loja",
      "region": "br",
      "paid": false,
      "search": "https://store.example/?s={query}",
      "cart": {
        "url": "https://store.example/checkout-link/?products={items}",
        "item": "{id}:{count}",
        "between": ","
      }
    }
  },
  "products": {
    "uno": { "uma-loja": "1511" },
    "resistor:220 Ω": { "uma-loja": { "id": "2075", "pack": 10 } },
    "led": { "uma-loja": { "id": "934", "pack": 5 } }
  }
}
```

- **`cart`** é como a loja recebe um carrinho em um endereço. `url` tem `{items}` uma
  vez, onde entram as coisas. `item` é como cada uma se escreve: `{id}` é o produto,
  `{count}` a quantidade e `{n}` o número dela na lista, a partir de 1, para a loja
  que as numera. `between` vai entre duas delas, e é `&` se nada for dito.
- **`products`** usa as mesmas chaves de `links`: um tipo de componente, ou um tipo e
  um valor. Cada um é o código do produto na loja, ou o código e quantos vêm no
  pacote, em `pack`.
- **O produto de um tipo que tem valores é um sortimento**, com um `pack` de cada
  valor: LEDs vermelhos e verdes levam uma caixa, e não duas. O de um valor vem antes.
  `"mixed": true` diz o mesmo do produto de um valor só, para a caixa que tem
  apenas alguns deles.
- **`also`** é o que tem de ir junto com um produto, pelo código na loja: o cabo de
  uma placa vendida sem ele, `{ "id": "403", "also": ["428"] }`.

Formas que se sabe que existem:

| Tipo de loja | `url` | `item` | `between` |
| --- | --- | --- | --- |
| WooCommerce, 10 ou mais nova ([o guia dele](https://developer.woocommerce.com/docs/best-practices/urls-and-routing/checkout-urls/)) | `https://…/checkout-link/?products={items}` | `{id}:{count}` | `,` |
| Shopify ([o guia dele](https://shopify.dev/docs/apps/build/checkout/create-cart-permalinks)) | `https://…/cart/{items}?storefront=true` | `{id}:{count}`, com o número da variante | `,` |

**A Amazon não está nela.** O endereço dela que enche o carrinho,
`/gp/aws/cart/add.html`, pediu login em 31/12/2026, no Brasil e nos Estados Unidos,
e o guia dele saiu do ar. Para ela, o botão abre a página de cada coisa.

Abra o endereço sem entrar em conta nenhuma antes de pôr uma loja na tabela: ela
pode ter desligado isso.

```sh
node scripts/check-links.mjs links.json 'uno=1&resistor:220%20%CE%A9=5'
```

diz o que há de errado em uma tabela e onde, o que falta em cada loja e o endereço
que cada uma dá para uma lista. Não pergunta nada a loja nenhuma.

### A tabela deste repositório

Ela não paga ninguém. Em 31/12/2026 os dois carrinhos dela foram abertos, sem conta.
O do Instituto Digital, no Brasil, tinha as onze coisas do exemplo Crossing, nas
quantidades certas. O da Arduino Store dos Estados Unidos tinha os oito produtos
pedidos, mas ela vende poucos componentes avulsos: do Crossing, tem a placa, a
protoboard, os LEDs, o botão e os fios. Os produtos são os que as lojas tinham
naquele dia.

A tabela real, com as marcas de afiliado, vem do segredo `PROTOBENCH_SHOP_LINKS`
quando o site é publicado, e não está no repositório. Um carrinho que paga é avisado
como qualquer outro link que paga: [uma vez, em uma
linha](shopping-list.md#two-rules).
