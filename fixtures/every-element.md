---
title: Every element
owner: Gloss tests
---

# Every element in one file

A paragraph with **bold words**, *slanted words*, ~~struck words~~, `inline code`, a [link to the direct file](direct.md), a web address https://example.com, and a footnote.[^first]

## Headings

### Third level

#### Fourth level

##### Fifth level

###### Sixth level

## Lists

- bullet one
- bullet two
  - nested bullet
    - nested twice

1. first step
2. second step
   1. step inside a step

- [x] task that is done
- [ ] task that is open

## Table

| Left name | Centre count | Right price |
|:----------|:------------:|------------:|
| apple     | 3            | 1.20        |
| pear      | 12           | 10.80       |

## Code

```rust
fn main() {
    let total = 2 + 2;
    println!("total is {total}");
}
```

## Quote and alert

> A quoted line.

> [!WARNING]
> The alert words.

Words above the rule.

---

Words below the rule.

## Pictures

![local picture](picture.png)

![web picture](https://www.rust-lang.org/logos/rust-logo-128x128.png)

## More than CommonMark

This is ==marked text== in a line.

Water is H<sub>2</sub>O and the area is 9 m<sup>2</sup>. Press <kbd>Ctrl</kbd> to go. Party :tada: time.

Gloss
: A note in the margin.

<details>
<summary>Summary line</summary>

Words inside the details.

</details>

<table><tr><td>raw html cell</td></tr></table>

[^first]: The footnote words.
