-- End to end encrypted sync (src/vault.rs). Run in the SQL editor before releasing the build that uses it; running it
-- again is safe, and brings a table made by an earlier version of this file up to date.
-- A table of its own: versions up to 0.1.45 would read a sealed document in sync_items as an empty list, and delete
-- the history and bookmarks on that computer to match. They find sync_items empty instead, which deletes nothing.
create table if not exists public.sync_sealed (
  user_id uuid not null references auth.users on delete cascade default auth.uid(),
  kind text not null,
  data text not null,
  primary key (user_id, kind)
);
alter table public.sync_sealed drop constraint if exists sync_sealed_kind_check;
alter table public.sync_sealed add constraint sync_sealed_kind_check
  check (kind in ('history', 'bookmarks', 'folders', 'extensions', 'settings', 'spaces', 'tabs', 'passwords'));
alter table public.sync_sealed enable row level security;
drop policy if exists "own sealed sync: all" on public.sync_sealed;
create policy "own sealed sync: all" on public.sync_sealed for all using (auth.uid() = user_id) with check (auth.uid() = user_id);
revoke truncate on public.sync_sealed from anon, authenticated;
