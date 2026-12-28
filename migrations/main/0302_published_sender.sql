-- The sender name is part of what is published, so editing a draft does not change live mail.
alter table email_templates add column published_sender_name text;
