(create_table (object_reference name: (identifier) @def.type))
(create_view (object_reference name: (identifier) @def.type))
(column_definition name: (identifier) @def.field)
(create_function (object_reference name: (identifier) @def.function))
(object_reference name: (identifier) @name)
(field name: (identifier) @name)
(comment) @text.comment
(marginalia) @text.comment
