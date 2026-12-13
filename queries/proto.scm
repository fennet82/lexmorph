(message (message_name (identifier) @def.type))
(enum (enum_name (identifier) @def.type))
(service (service_name (identifier) @def.type))
(rpc (rpc_name (identifier) @def.function))
(field (identifier) @def.field)
(enum_field (identifier) @def.field)
(message_or_enum_type (identifier) @name)
(type (message_or_enum_type (identifier) @name))
(package) @import
(import) @import
(comment) @text.comment
