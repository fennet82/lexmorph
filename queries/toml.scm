(table (bare_key) @text.field)
(table (dotted_key (bare_key) @text.field))
(table_array_element (bare_key) @text.field)
(pair (bare_key) @text.field)
(pair (dotted_key (bare_key) @text.field))
(quoted_key) @text.field
(string) @text.string
(comment) @text.comment
; dependency names belong to the package registry, not to this project
((table (bare_key) @_t (pair (bare_key) @skip)) (#match? @_t "dependencies$"))
((table (dotted_key (bare_key) @_t . (bare_key) @skip)) (#match? @_t "dependencies$"))
