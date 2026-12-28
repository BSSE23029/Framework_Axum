select table_name::text as "table!", column_name::text as "column!"
from information_schema.columns where table_schema = 'public'
