-- Registering a push token clears it from every other device row.
create index devices_push_token on devices (push_token) where push_token is not null;
