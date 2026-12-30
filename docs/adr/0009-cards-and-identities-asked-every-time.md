# 9. Cards and identities: asked every time

## Status

Accepted.

## Context

A login belongs to an address, and that is what decides which page may have it. A card belongs to none: nothing in the vault says
whether the page that asks for it is a shop or a copy of one. The extension can say which fields a page has, but a page is written
by whoever made it, and can look like anything.

## Decision

Every request opens a window of Scrigno, which shows the address and lets the person pick a card, an identity, or both. It lists
the values the page will get, and the page gets those and no others. Nothing is remembered between requests. Before the answer
the extension learns nothing of the vault, except that there is nothing to offer.

A card is not given over a connection that is not encrypted. Its PIN cannot be asked for: the message has no name for it. Only
empty fields that the person can see are written, in the page's top frame.

## Consequences

- One more window at each checkout. It is the moment when looking at the address is worth it.
- Card fields kept in the frame of a payment service are out of reach. The extension says so, and names the site they belong to;
  the card is copied from Scrigno. The quick search gives its number, expiry and security code one after the other.
- Fields are recognised by `autocomplete`, and by English and Italian words where a page has none. A form that uses neither is not
  recognised.
- An identity has its address in parts, which are ordinary named fields: the format of the vault does not change.

## Alternatives considered

- **Choosing in the extension's window.** Fewer steps, but the browser would hold the list of cards, and any program able to
  drive the extension could have one without a decision in Scrigno.
- **An approval for each site until lock**, as for logins. The approval of a login rests on the address saved in it. Here there is
  nothing to rest on, and a second request from the same page would get the card unseen.
- **Access to all frames**, to reach the payment service's fields. It takes a permission for every site, which the extension does
  not have and is better off without.
