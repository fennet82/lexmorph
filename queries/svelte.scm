; lang-specific patterns come first: the lowest pattern wins for one region
((script_element (start_tag (attribute (attribute_name) @_n (quoted_attribute_value (attribute_value) @_v))) (raw_text) @inject.typescript)
  (#eq? @_n "lang") (#any-of? @_v "ts" "typescript"))
((style_element (start_tag (attribute (attribute_name) @_n (quoted_attribute_value (attribute_value) @_v))) (raw_text) @inject.scss)
  (#eq? @_n "lang") (#eq? @_v "scss"))
((style_element (start_tag (attribute (attribute_name) @_n (quoted_attribute_value (attribute_value) @_v))) (raw_text) @inject.less)
  (#eq? @_n "lang") (#eq? @_v "less"))
(script_element (raw_text) @inject.javascript)
(style_element (raw_text) @inject.css)
((attribute (attribute_name) @_n (quoted_attribute_value (attribute_value) @classes))
  (#any-of? @_n "class" "id"))
(comment) @text.comment
(text) @text.text
; file references follow renames; ids and classes link to selectors
((attribute (attribute_name) @_n (quoted_attribute_value (attribute_value) @include))
  (#any-of? @_n "src" "href") (#not-match? @include "^([a-z]+:|#|/)"))
((attribute (attribute_name) @_n (quoted_attribute_value (attribute_value) @classes))
  (#eq? @_n "href") (#match? @classes "^#"))
((attribute (attribute_name) @_n (quoted_attribute_value (attribute_value) @classes))
  (#eq? @_n "for"))
; {expr}, on:click={...}, {#each items as it}
(svelte_raw_text) @names
((attribute (attribute_name) @classes) (#match? @classes "^class:"))
