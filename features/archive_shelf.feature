@archive-shelf
Feature: Archive section
  As a developer who archives finished projects
  I want to browse and search the ZIP files in my archive folder
  So that I can find a saved file without unpacking a whole project

  The archive folder is the index. ZIPs the owner adds or moves away by hand
  are reflected the next time the section is looked at.

  Background:
    Given Projectarium has an archive folder

  Scenario: A ZIP dropped into the archive folder is listed
    Given the owner copies a project ZIP into the archive folder
    When the owner opens the Archive section
    Then the ZIP is listed with its size, date and number of items

  Scenario: An archive Projectarium made is named after its project
    Given a project was archived by Projectarium
    When the owner opens the Archive section
    Then the archive is listed under the project's name

  Scenario: A ZIP moved out of the archive folder disappears
    Given a listed ZIP is moved out of the archive folder
    When the owner returns to the Archive section
    Then the ZIP is no longer listed
    And its saved file list is discarded

  Scenario: Browsing the folders inside an archive
    Given a listed ZIP holds a project with nested folders
    When the owner opens a folder inside the ZIP
    Then the files and folders it contains are shown

  Scenario: Searching file names across every archive
    Given several ZIPs are in the archive folder
    When the owner searches for words from a file name
    Then each archive holding a matching file is shown with those files

  Scenario: Previewing a text file without unpacking the archive
    Given a listed ZIP holds a notes file
    When the owner chooses the notes file
    Then the start of its text is shown

  Scenario: A binary file is not shown as text
    Given a listed ZIP holds an image
    When the owner chooses the image
    Then Projectarium offers to save a copy instead of showing it

  Scenario: Saving a copy of one file
    Given a listed ZIP holds a log file
    When the owner saves a copy of the log file to a chosen folder
    Then only that file is written there
    And the ZIP is unchanged

  Scenario: An online-only cloud file is listed but not downloaded
    Given a ZIP in the archive folder is an online-only cloud file
    When the owner opens the Archive section
    Then the ZIP is listed
    And its contents are not read until it is made available offline

  Scenario: Linked folders are not followed
    Given the archive folder contains a link to another folder of ZIPs
    When the owner opens the Archive section
    Then ZIPs behind the link are not listed
