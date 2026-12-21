-- End to end encrypted sync (src/vault.rs). Run once in the SQL editor, before releasing the build that uses it.
-- A table of its own: versions up to 0.1.45 would read a sealed document in sync_items as an empty list, and delete
-- the history and bookmarks on that computer to match. They find sync_items empty instead, which deletes nothing.
create table public.sync_sealed (
  user_id uuid not null references auth.users on delete cascade default auth.uid(),
  kind text not null check (kind in ('history', 'bookmarks', 'folders', 'extensions')),
  data text not null,
  primary key (user_id, kind)
);
alter table public.sync_sealed enable row level security;
create policy "own sealed sync: all" on public.sync_sealed for all using (auth.uid() = user_id) with check (auth.uid() = user_id);
revoke truncate on public.sync_sealed from anon, authenticated;
