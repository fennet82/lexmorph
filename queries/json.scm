(pair key: (string (string_content) @text.field))
(pair value: (string (string_content) @text.string))
(array (string (string_content) @text.string))
(comment) @text.comment
; dependency names belong to the package registry, not to this project
((pair key: (string (string_content) @_k) value: (object (pair key: (string (string_content) @skip))))
  (#match? @_k "[dD]ependencies$"))
