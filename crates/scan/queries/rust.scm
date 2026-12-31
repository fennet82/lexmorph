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
; a path inside this crate is renamed like any other use; only other crates' paths are imports
(use_declaration argument: (_) @import (#not-match? @import "^(crate|self|super)::"))
(mod_item name: (identifier) @import)
[(identifier) (type_identifier) (field_identifier) (shorthand_field_identifier)] @name
(string_content) @text.string
(line_comment) @text.comment
(block_comment) @text.comment
; inline format arguments: println!("{bla:?}")
(macro_invocation (token_tree (string_literal (string_content) @names.format)))
(macro_invocation (token_tree (raw_string_literal (string_content) @names.format)))
