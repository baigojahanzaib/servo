# Increment 211 — form structure roles

Native `<fieldset>` now serializes as AccessKit `Group`, `<legend>` as `Legend`, and `<output>` as
`Status`. This exposes basic form structure and output semantics without conflating fieldsets with
generic divs. Legend-as-fieldset-name computation remains a separate accessible-name architecture
increment.
