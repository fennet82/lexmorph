(function_item name: (identifier) @def.function)
(function_signature_item name: (identifier) @def.function)
(struct_item name: (type_identifier) @def.type)
(enum_item name: (type_identifier) @def.type)
(union_item name: (type_identifier) @def.type)
(trait_item name: (type_identifier) @def.type)
(type_item name: (type_identifier) @def.type)
(enum_variant name: (identifier) @def.type)
(field_declaration name: (field_identifier) @def.field)
(parameter pattern: (identifier) @def.parameter)
(let_declaration pattern: (identifier) @def.variable)
(const_item name: (identifier) @def.variable)
(static_item name: (identifier) @def.variable)
; a path inside the project is renamed like any other use; only other crates' paths are imports
(use_declaration argument: (_) @import.crate)
; the modules on a path: `mod` items are not renamed, so neither are these
(scoped_identifier path: [(identifier) @import (scoped_identifier name: (identifier) @import)] (#match? @import "^[a-z_]"))
(scoped_type_identifier path: [(identifier) @import (scoped_identifier name: (identifier) @import)] (#match? @import "^[a-z_]"))
(scoped_use_list path: [(identifier) @import (scoped_identifier name: (identifier) @import)] (#match? @import "^[a-z_]"))
(use_wildcard [(identifier) @import (scoped_identifier name: (identifier) @import)] (#match? @import "^[a-z_]"))
(mod_item name: (identifier) @import)
; the last name of a `use` can be a module too
(use_declaration argument: [
  (scoped_identifier path: (_) @external.from name: (identifier) @import.module)
  (use_as_clause path: (scoped_identifier path: (_) @external.from name: (identifier) @import.module))])
(scoped_use_list path: (_) @external.from list: (use_list [
  (identifier) @import.module
  (use_as_clause path: (identifier) @import.module)]))
[(identifier) (type_identifier) (field_identifier) (shorthand_field_identifier)] @name
(string_content) @text.string
(line_comment) @text.comment
(block_comment) @text.comment
; inline format arguments: println!("{bla:?}")
(macro_invocation (token_tree [(string_literal (string_content) @names.format) (raw_string_literal (string_content) @names.format)]))
