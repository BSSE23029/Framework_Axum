select table_name::text as "table_name!", column_name::text as "column_name!", data_type::text as "data_type!", is_nullable::text as "is_nullable!"
from information_schema.columns
where table_schema = 'public'
order by table_name, ordinal_position
