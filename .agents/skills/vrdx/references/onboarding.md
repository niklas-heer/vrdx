<!-- vrdx:onboarding -->
# Onboarding existing decisions

Use this once when a project adopts vrdx and already has ADRs, a decision log or
design notes with explicit choices. `vrdx init` reports the folders it
recognises; look for the rest. The goal is one record per past decision.

1. List the sources and confirm them with the user, together with the final
   collection folder. If it is not `decisions`, change `folder` in step 5.
   Write a name that starts with a dash as `./-name`.
   If old files already sit in that folder, `vrdx new` refuses to run there.
   Ask the user whether to move them out with `git mv` in step 5 or to choose
   another folder.
2. Create one record per source in a clean staging folder, oldest first:

   ```sh
   vrdx --dir decisions-import new --from-json - --json <<'JSON'
   {"title":"...","decision":"...","why":"...","consequences":["..."],"date":"YYYY-MM-DD","status":"accepted","tags":["..."]}
   JSON
   ```

   - Condense the source, keep wording that matters and name its path in `why`.
   - `date`: the source's date. If it has none, omit the field (vrdx uses today)
     and report it.
   - `status`: `accepted`, `rejected` or `deprecated` as in the source, `proposed`
     if it states none. `new` refuses `superseded`: use `accepted` for now.
   - Note `id` and `file` in each reply.
3. When all records exist, edit their `+++` headers in one pass, before you run
   vrdx again:
   - replaced record: `status = "superseded"`
   - its replacement: `supersedes = ["FULL_OLD_ID"]`
   - topical link: `related_to = ["FULL_ID"]`

   A superseded record needs exactly one replacement, which must not be
   `proposed` or `rejected`. If the source names none, use `deprecated` and report it.
4. Check the result and repair every finding before you go on:

   ```sh
   vrdx --dir decisions-import validate --json
   vrdx --dir decisions-import fmt
   ```

5. Only now switch folders. If the user chose to move old files out of the final
   folder, run that `git mv` first. Run this block as a whole:

   ```sh
   folder="decisions"
   mkdir -p "$folder"
   total=$(find "$folder/" decisions-import -name '*.md' | wc -l)
   taken=$(for file in decisions-import/*.md; do
     name="$folder/${file##*/}"
     if [ -e "$name" ] || [ -L "$name" ]; then echo "$name"; fi
   done)
   if [ -n "$taken" ]; then
     echo "Nothing was moved. These files already exist: $taken" >&2
     false
   else
     mv -n decisions-import/*.md "$folder/" &&
     rmdir decisions-import &&
     [ "$(find "$folder/" -name '*.md' | wc -l)" -eq "$total" ] &&
     vrdx --dir "$folder" validate --json &&
     vrdx --dir "$folder" init
   fi
   ```

   If it names existing files, rename those files in `decisions-import`:
   add `-2` before `.md`, then run it again. The ID is in the header, so this is
   safe. Check that `records` in the JSON reply is the number you expect. If it
   fails later, stop and compare both folders. Never overwrite a record.

6. Keep the original files unless the user asks to remove them. Report the
   imported count, skipped sources with reasons, and unknown dates or statuses.

Never invent dates, authors, approvals or reasons the source does not state.
