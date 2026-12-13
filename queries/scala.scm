(class_definition name: (identifier) @def.type)
(object_definition name: (identifier) @def.type)
(trait_definition name: (identifier) @def.type)
(function_definition name: (identifier) @def.function)
(function_declaration name: (identifier) @def.function)
(class_parameter name: (identifier) @def.field)
(parameter name: (identifier) @def.parameter)
(val_definition pattern: (identifier) @def.variable)
(var_definition pattern: (identifier) @def.variable)
(package_clause) @import
(import_declaration) @import
[(identifier) (type_identifier)] @name
(comment) @text.comment
(block_comment) @text.comment
(string) @text.string
