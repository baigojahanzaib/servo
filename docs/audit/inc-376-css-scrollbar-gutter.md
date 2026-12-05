# inc-376: CSS scrollbar-gutter audit

## Evidence

Exact Linux release probe compared `overflow-y: scroll` elements with and
without `scrollbar-gutter: stable`:

```text
{"id":"s","clientWidth":100,"offsetWidth":100,"overflow":"scroll"}
{"id":"c","clientWidth":100,"offsetWidth":100,"overflow":"scroll"}
```

`scrollbarGutter` is absent from computed-style serialization. Source
inspection shows the longhand is Gecko-only:

```toml
[scrollbar-gutter]
engine = "gecko"
```

## Conclusion

`scrollbar-gutter` is absent in Servo: it is not generated for Servo parsing
or computed style, and no layout reservation exists. Implementing it requires
both enabling the longhand and integrating gutter space into scroll-container
layout; simply ungating parsing would not change rendering.
