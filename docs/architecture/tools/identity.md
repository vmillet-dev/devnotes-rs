# The identity tool

A fictitious person, firm and account, valid where a key says so, for thirteen countries.
[Home](../README.md) · [Tools](tools.md)

**In short**

- One list of names, with no origin and no country attached to any; a country is a profile.
- The lists are compiled in (`include_str!`) and each is held whole by a test.
- A number that encodes its bearer is read off the person, never drawn beside them.
- What has no key is said; what may ring someone's phone is said.

## The identity tool is that design, for thirteen countries

`tools/identity.rs` and `ui/src/tools/catalogue/identity.rs`: a pure function of the options and
a seed. Four files under `tools/identity/`, each one thing:

| File         | Holds                                                                                                       |
| ------------ | ----------------------------------------------------------------------------------------------------------- |
| `data.rs`    | the lists — one file of names, a file of places and streets a country — compiled in and held whole by tests |
| `profile.rs` | a country in a few lines: the order of an address, a phone number's shape, a firm — nothing of a name       |
| `numbers.rs` | the keys, a function each, each held to an example its country publishes                                    |
| `papers.rs`  | the numbers of a person, a firm and an account, built on `numbers.rs`                                       |

### The lists

- ⚠️ **One list of names** (`names.txt`): given names of women, of men, and surnames, in
  alphabetical order, every country drawing from it — any name may come out anywhere. Names are
  **never sorted by origin or by country**: not in the data, a file's name, an order, the code or a
  test.
- **A country is a profile**: about twenty-five places (postcode, city, region), thirty streets,
  and its formats. One more country costs a profile and its places (`places/<country>.txt`, named
  in `data.rs`), not a list of names.
- **The budget is 100 KB for every list together** (`BUDGET`, a test summing the files); they weigh
  about 36 KB.
- ⚠️ **Compiled in** (`include_str!` in `data.rs`): the standalone executable is one file with no
  folder beside it. Parsed once, at the first card (`data::library`, a `LazyLock`).
- ⚠️ **A list is held whole by a test, not checked at run time**
  (`every_list_compiled_in_is_whole`), so the tool has no « unreadable » answer; a test holds the
  folder to one file of names and a file a country.
- **Written by hand**, from the most frequent names and larger towns, in Latin script (a name
  written otherwise is romanised). The towns' and banks' codes were not checked against official
  registers: a wrong one still passes its key, and names another town.

### Drawing a person

- **The seed is text**, hashed to the number the tools' `Draw` takes; none given, one is drawn and
  said, and typing it back gives that person again. ⚠️ Only today's **year** is read, so a seed
  gives the same person all year.
- ⚠️ **Every draw is made in one order whatever the options**: an imposed sex still costs its draw,
  so changing an option changes what it names and nothing else. The same seed gives the same names
  whatever the country.
- **A place says what its country needs** (`Place`): a code (an INSEE commune, an Italian
  land-registry code, a state's letters), a postcode pattern, a phone prefix, a language tag where a
  country speaks several (Brussels takes French streets and « SRL », Antwerp Dutch and « BV »).
  **An address is written in the country's order** (`Address::formatted`).
- ⚠️ **A surname in `-ski`, `-cki` or `-dzki` follows the person** (`data::borne`): a woman's ends in
  `-a` — the grammar of the name, read off its ending.

### Numbers

- **One implementation generates and verifies**: the IBAN's digits and the Luhn digit are
  `tools/checks.rs`'s, and the test asks the checks tool whether each IBAN is valid, national key
  included (France, Belgium, Spain, Italy's CIN, Portugal, the Netherlands, Poland).
- **A number that encodes its bearer is read off them** (`papers::Bearer`): France's NIR (sex, year,
  month, commune, Corsica's `2A`), Belgium's national number, the codice fiscale, the PESEL, the
  personnummer. The others are a drawn body and its key (Steuer-ID, DNI, NIF, partita IVA, BSN,
  AHV, NIP, REGON, the SIN…).
- ⚠️ **What has no key is said, not dressed up** (`papers::UNKEYED`, `IdentityAnswer::unkeyed`): a
  National Insurance number, a company number, a sort code carry « no key » on their row. A country
  whose firms have no keyed number answers none.
- **Harmless where a range is kept for it**: `example.com` everywhere; phone numbers in the blocks
  the regulator keeps for fiction in France, the United Kingdom, the United States and Canada; the
  ten US social security numbers kept for advertisements. ⚠️ Elsewhere a number of the right shape
  may ring someone's (`Profile`'s `fiction_phones`), and its row says so. No range exists for an
  IBAN or a tax number: one that passes its key may be someone's.

### On screen, and out

- ⚠️ **The card evokes one and imitates none**: a monogram where a photo would be, no emblem, no
  flag, no machine-readable zone. A number that is the person's own is shown under the name its
  country gives it.
- **Out**: « Copy as JSON » and the note take the JSON Rust wrote (`IdentityAnswer::json`); a batch
  of one to a hundred people is a file, JSON or CSV, written by Rust, several countries taking their
  turn (`PeopleBatch`). A CSV opens on a UTF-8 BOM and is separated as chosen (`CsvSeparator`, kept
  as `csvSeparator`).
