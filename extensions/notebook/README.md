# Notebook

**English** · [简体中文](README_zh.md)

Install and enable **Notebook** in **Extensions**. For local builds, confirm panel trust on this client. Disabling or uninstalling the extension keeps notes in their original projects.

- Right-click a message and choose **Add to new note**. For an excerpt, highlight text first, then right-click and choose **Save selection as note**.
- For several messages, right-click and choose **Select messages for note**. Check messages in the same chat and click **Add to new note**. **Select all loaded messages** includes only the text messages currently loaded. The note keeps speakers and chat order.
- Edit the title and text, then click **Save** or press Ctrl+S (⌘S on macOS). Open **Notebook** on the right to create, search by title or text, edit or copy notes. Click the source below a note to jump to the original message, or the first message in a group of excerpts.
- Click the trash icon in the top right of a note card, then click **Delete**. The original messages remain in the chat.

Notes share the project database on the host running airoom. Anyone with access to the project can view them. Notes capture text only and omit attachments. Deleting the original chat removes the link and keeps the note.

Notebook requires panel API 2 and `workspaceExtension`. Update and restart airoom before updating the plugin. Opening a project imports existing notes once. The original table remains available for rollback. Later edits do not sync between versions.
