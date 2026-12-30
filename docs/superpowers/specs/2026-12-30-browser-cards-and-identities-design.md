# Cards and identities in the browser, on request

Status: approved on 2026-12-30, with approach 1 (asked every time in Scrigno's window).

## Intent

The extension fills in logins, but at a checkout the card and the address are still copied by hand, one value at a time. The same
button should fill them in, without turning a card into something a page can get by looking like a shop.

## What is different from a login

A login belongs to an address, and Scrigno gives it to that address alone. A card belongs to none: **nothing in the vault says
whether the page is the right one.** Only the person can judge, so the person is asked every time, with the address in sight.

## Goals

- The button (or its shortcut) on a page with card or address fields opens a window of Scrigno to pick a card, an identity, or
  both. One confirmation fills the page.
- The extension learns nothing of what is in the vault before the confirmation, and then only the values the page has a field for.
- The extension's permissions do not change.
- An identity holds an address in parts, as sites ask for it.
- Where the card's fields are out of reach, the person is told so, also when the rest of the page is filled in, and that the
  values can be copied from Scrigno.

## Non-goals (this version)

- Card fields inside a payment provider's frame. The extension has no access there, and getting it means permanent access to
  those sites. It can be added later.
- Saving a card or an address typed in a page.
- The date of birth: it is kept as free text, and a day taken for a month is worse than an empty field.
- Documents, tax codes, bank accounts, separate phone prefixes.
- Sending the form.

## Anti-goals

It has failed, even if it fills, when a card reaches a page without a confirmation for that very time, when a page gets a value the
window did not name, when the PIN leaves the vault, or when something the person typed is written over.

## Approaches

1. **Ask every time, in Scrigno's window (chosen).** One confirmation more than a login on an address already approved.
2. **The same, and access to payment frames.** Works in more shops. The extension would be able to read those sites at all times, and
   the list of providers would never be complete.
3. **Pick in the extension's window, approved until lock.** One step less, but on a false shop one careless click would be enough,
   and the extension would see the list of the cards.

## How it works

### On the page

The script that looks for login fields also looks for these, in the top frame:

- **Card:** holder, number, expiry (one field, or month and year), security code.
- **Person:** first name, last name, full name, email, phone, address (one field, or street lines), postal code, city, province, country.

The page's own marks count first (`autocomplete`: `cc-number`, `postal-code`, `address-level2`, ... as the HTML standard defines
them). Without them, the field's name, label and placeholder, by English and Italian words. Text fields, text areas and lists, and
password fields for the security code alone. Fields that cannot be seen do not count, nor those placed outside the page: a form can
ask for a name and hide the rest.

**The page has a card** when it has the number, any field with a card's mark, or two unmarked kinds in one form. **It has a person** when
one form has two kinds, marked or not: an email alone, a search box or a newsletter is not a form for details.

**Card fields come first.** This script runs before the one for logins and leaves a note, in the extension's own world, of the fields it
took for a card's. The login script skips those, or it would take a security code for a password or a one-time code, and offer
to save it. A field that says only "verification code" is a card's when the same form has the number or the expiry.

**Only empty fields are asked for**, so the window names what will be written and nothing else. A list counts as empty while it is on the
choice the page gave it.

**One address at a time.** Delivery and billing may be of two people. Fields are split by the page's marks (`shipping`, `billing`), by form,
and where a kind comes a second time. The button fills the part the cursor is in, or else the first with empty fields; pressing it
again fills the next one, with another identity if need be. The window says which one it is when the page does.

What the button does:

| The page has | Result |
| --- | --- |
| login fields, no details | as today |
| a card or a person, and no password field | the window for details |
| both | the extension's window asks which: the login (or the new password), or card and identity |
| an email field alone | as today: a username |
| details, all filled already | says so |
| nothing to fill, and a visible frame of another site that says it is for a card or a payment | says so, names that site, and says that the values can be copied from Scrigno |

A page often has the address itself and the card in such a frame. Then the request says so, and the Card row of the window reads "in a
frame of another site: copy it from Scrigno" in place of the cards. The extension's text does not name the quick search as the
only way: Linux has none, and elsewhere it is off until turned on. The item's page in Scrigno has a button to copy each value.

### In Scrigno

A window for each request, never remembered:

```text
Fill in your details?
“Dia” asks for this page
Page       https://shop.example
           You have a login saved for this address
Card       ( ) None   (•) Visa •••• 1234   ( ) Mastercard •••• 9876, expired
Identity   ( ) None   (•) Anna Rossi, Milano
Fills in   card number, expiry, security code, first name, last name, street, postal code, city
Scrigno cannot tell whether this shop is the real one: check the address.
                                                  [Deny]  [Fill in]
```

- A row is there only if the page has fields for it and the vault has an active item with something for them, or for a card in a frame.
- **Fills in** follows the choice, and is exactly what the page will get. With both on None the button is off.
- First come favourites, then the items changed last. The first is picked already, but not an expired card when there is another.
- The line about a saved login uses the rule that fills logins in. Its absence is not a warning: most shops have none.
- **A card is not offered over `http`**, `localhost` excepted. An identity is, with the warning logins have.
- The rest is as for the other requests: only the real `scrigno` program is heard, four wait at most, for 60 seconds each; a refusal
  lasts 30 seconds for that browser and address; the buttons work after a moment; SSH and command line requests come first; locking
  answers "locked". The Browser switch in Settings covers this too.
- The PIN is not among the things that can be asked for: the message has no name for it.

The activity log gets a line when something is given: which items, which kinds of value, which address. The person may want to
know who has a card. A refusal or a request without an answer is logged without the address, so that the log does not become a list
of the shops visited.

With no card and no identity to offer, the extension says so. That answer tells a program that can ask only that there is none.

### Back on the page

The values travel as a login's do: one-time number, same tab, top frame, same origin, once, within ten seconds.

- **Only empty fields are written**, looked at again now: the person may have typed meanwhile.
- Number: digits only, over four fields when the page has four of them.
- Expiry: as the field wants it. `MM/YY`, or `MM/YYYY` when its length, pattern or placeholder says so; month and year apart, with two
  or four digits, or by choice in a list; `YYYY-MM` for a month field.
- Country: in a list, by its code or by its name in English, Italian or the page's language (`Intl.DisplayNames`, no table of ours).
- Province: in a list, the choice whose value or text is what the identity has. Else it stays as it was.
- When something could not be written, the button gets a mark of its own and its tooltip names what is missing: "Filled in, but not:
  province". The extension's window says it too, if it is still open. Nothing is drawn in the page, where the empty field shows.

### An identity with its address in parts

New fields: **Postal code**, **City**, **Province**, **Country**. The field **Address** stays and becomes the street and number.

- They are ordinary named fields, so the vault's format does not change: an older version shows and keeps them.
- Editing an identity shows the ones it lacks, empty. Those left empty are not saved. A card gets the same treatment.
- An identity made before has the whole address in one line. While postal code and city are both missing, that line is given only to a
  page with one field for the whole address, never to one for the street. The window then says that the address is in one piece
  and that it can be split in Scrigno.
- A page with one field for everything gets the parts put together, one per line in a text area and with commas elsewhere.
- **Import** (1PUX and Bitwarden) puts the parts in their fields instead of joining them. An identity imported before, with the
  joined address, still counts as already there when the same file is imported again.
- **Export** puts them in `city`, `state`, `postalCode` and `country`. `country` is there a code of two letters: another text goes
  into a named field, as everything without a place does.
- The sample vault gets an address, for the pictures.

### Copying from the quick search

For a card: Enter copies the number (as today), ⌘Enter the expiry as `MM/YY`, ⌥Enter the security code. The window names them, and
shows no value, as now.

These come three in a row, and the window closes after each. So for two minutes after a copy, and until Scrigno locks, the item
used last comes first when nothing is typed.

## Where the code goes

- `src/browser/details/`: the rules (what is asked, what is offered, what is given), like `saving/` and `passkeys/`. It does not touch the
  window.
- `src/browser/protocol.rs`: `details` in the request (kinds of field) and in the response (values, wiped on drop).
- `src/vault/item.rs`: the new known fields. An address put together from its parts, and an expiry read, are pure functions beside it.
- `src/ui/windows/details_approval.rs`, and `--view details` for the check picture.
- `extension/details.js`: recognising and writing these fields. Like `page.js` it is injected on its own, so it stands alone. It is
  listed in `bundle.rs`.
- `src/ui/quick/find.rs`: what a card copies.

## What it does not protect against

For the threat model, with the change:

- A false shop at an address the person takes for the real one gets what the person confirms.
- Once written, the values belong to the page: its scripts and other extensions can read them.
- A field covered by something else, or in the colour of the page, counts as seen. **Fills in** is what gives it away.
- A program running as the same user can open this window, as it can for logins. It names that program.
- What is copied can be read by other programs until it is cleared.

## Checks

- Unit tests for each rule above; the login tests that exist, unchanged; property tests: no request gets a value of a kind that was not in the window, no input to the
  message makes it panic, an export of identities imported back changes nothing.
- The message parser in the fuzz target that exists for the browser, with new seeds.
- In a real Chrome with a temporary profile, on local pages: marked and unmarked forms in both languages, lists, month and year apart,
  four fields for the number, something typed already, hidden and misplaced fields, a security code in a password field, delivery and billing, login and details on one page, a payment
  frame alone and beside an address, a page that moves before the fill, a refusal, `http`.
- By hand before publishing: the person's trial in Dia, with a made-up vault and on local pages. No real card is needed.

## Order of work

1. The address in parts: fields, editing, import, export. Useful on its own.
2. Messages and rules, with tests.
3. The window and its pictures.
4. The extension and its tests in Chrome.
5. The quick search.
6. Docs in the same change: README, threat model, architecture, ADR 0009.
7. The trial, then one `feat` release after the person says yes.

## Left to the builder

The exact words used to recognise fields, names in the messages, texts, and how the lists in the window look with many items.
