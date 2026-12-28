select format('alter table %s drop constraint %I', conrelid::regclass, conname)
from pg_constraint
where contype = 'f' and confrelid in ('tenants'::regclass, 'users'::regclass)
