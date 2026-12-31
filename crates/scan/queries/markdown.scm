(inline) @text.text
; `[bla](./bla.md)`: links to files follow renames, URLs stay
(inline) @include.links
(link_reference_definition (link_label) @text.text)
((link_destination) @include (#not-match? @include "^<?([a-z]+:|#|/)"))
(fenced_code_block (info_string (language) @inject.lang) (code_fence_content) @inject.content)
