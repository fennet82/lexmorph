(function_declaration name: (identifier) @def.function)
(method_declaration name: (field_identifier) @def.function)
(type_spec name: (type_identifier) @def.type)
(field_declaration name: (field_identifier) @def.field)
(parameter_declaration name: (identifier) @def.parameter)
(short_var_declaration left: (expression_list (identifier) @def.variable))
(var_spec name: (identifier) @def.variable)
(const_spec name: (identifier) @def.variable)
(labeled_statement label: (label_name) @def.label)
(import_spec path: (interpreted_string_literal (interpreted_string_literal_content) @import))
(package_clause (package_identifier) @import)
[(identifier) (type_identifier) (field_identifier) (package_identifier) (label_name)] @name
(interpreted_string_literal_content) @text.string
(raw_string_literal_content) @text.string
(comment) @text.comment
