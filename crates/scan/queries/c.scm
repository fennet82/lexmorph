(function_declarator declarator: (identifier) @def.function)
(preproc_function_def name: (identifier) @def.function)
(struct_specifier name: (type_identifier) @def.type body: (_))
(union_specifier name: (type_identifier) @def.type body: (_))
(enum_specifier name: (type_identifier) @def.type body: (_))
(type_definition declarator: (type_identifier) @def.type)
(enumerator name: (identifier) @def.variable)
(field_declaration declarator: (field_identifier) @def.field)
(field_declaration declarator: (pointer_declarator declarator: (field_identifier) @def.field))
(field_declaration declarator: (array_declarator declarator: (field_identifier) @def.field))
(parameter_declaration declarator: (identifier) @def.parameter)
(parameter_declaration declarator: (pointer_declarator declarator: (identifier) @def.parameter))
(init_declarator declarator: (identifier) @def.variable)
(declaration declarator: (identifier) @def.variable)
(preproc_def name: (identifier) @def.variable)
(labeled_statement label: (statement_identifier) @def.label)
(preproc_include path: (string_literal (string_content) @include))
(preproc_include path: (system_lib_string) @import)
[(identifier) (type_identifier) (field_identifier) (statement_identifier)] @name
(string_content) @text.string
(comment) @text.comment
; macro bodies are token soup: link their identifiers by name
(preproc_arg) @names
