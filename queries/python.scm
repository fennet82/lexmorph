(function_definition name: (identifier) @def.function)
(class_definition name: (identifier) @def.type)
(parameters (identifier) @def.parameter)
(default_parameter name: (identifier) @def.parameter)
(typed_parameter (identifier) @def.parameter)
(typed_default_parameter name: (identifier) @def.parameter)
(lambda_parameters (identifier) @def.parameter)
(assignment left: (identifier) @def.variable)
(assignment left: (attribute attribute: (identifier) @def.field))
(import_statement) @import
(import_from_statement) @import
(identifier) @name
(string_content) @text.string
(comment) @text.comment
