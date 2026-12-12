"""The BacklotHub desktop app (step 5, TM-7): a separate PySide6 program (#54) over the service commands.

It talks to the database only through ``run_command`` (never SQL), takes its look and its translations from ``cfa4_qt``, and
gives every interactive widget an automation id (``objectName`` starting with ``backlot.``). It never runs in the editor's process.
"""
