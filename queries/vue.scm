; lang-specific patterns come first: the lowest pattern wins for one region
(script_element (start_tag (script_lang (ts_lang))) (raw_text) @inject.typescript)
(script_element (start_tag (script_lang (tsx_lang))) (raw_text) @inject.tsx)
(style_element (start_tag (style_lang (scss_val))) (raw_text) @inject.scss)
(script_element (raw_text) @inject.javascript)
(style_element (raw_text) @inject.css)
(interpolation (raw_text) @inject.javascript)
((attribute (attribute_name) @_n (quoted_attribute_value (attribute_value) @classes))
  (#any-of? @_n "class" "id"))
(comment) @text.comment
(text) @text.text
