Feature: Routine build cleanup
  Scenario Outline: Clean local output before a first commit
    Given a developer has verified <output> in a new local project
    When the developer reviews build cleanup
    Then the folder and its size appear without a Git warning
    And the developer can inspect the evidence on demand

    Examples:
      | output             |
      | npm dependencies   |
      | Python environment |
      | Cargo build        |

  Scenario: Keep unexpected work visible
    Given the build folder contains unrecognized work
    When the developer reviews cleanup
    Then the reason the folder cannot be deleted is visible immediately

  Scenario: Deliberate cleanup
    Given the developer selects verified output
    When the developer confirms permanent deletion
    Then only the selected output is deleted
    And a brief result offers an optional receipt

  Scenario: Save work before its first commit
    Given a new local repository has no remote
    When the developer confirms a full archive
    Then the archive preserves local work without requiring a commit

  Scenario: Protect a staged output
    Given the developer reviews a generated folder before the first commit
    When the developer stages a file from that folder before confirmation
    Then the earlier approval cannot delete the folder

  Scenario: Recover both versions of a draft
    Given the developer stages a draft before the first commit
    And the developer edits the draft again
    When the developer restores a full archive into a separate folder
    Then the staging area holds the earlier version
    And the working folder holds the latest edit

  @pa_7_5
  Scenario: Reclaim space without retaining another copy
    Given I have verified build output and unfinished source changes
    When I confirm permanent cleanup of the selected output
    Then the selected output is gone without a quarantine copy
    And the project and my source changes remain
    And I see the bytes removed and the observed change in free space when available

  @pa_7_5
  Scenario: Leave cleanup without confirming
    Given I have reviewed recommended build output
    When I close the review without approving deletion
    Then all output stays in place

  @pa_7_5
  Scenario: New work invalidates deletion
    Given I have reviewed a verified output folder
    And new work appears inside it before cleanup
    When I confirm the earlier selection
    Then the folder stays in place
    And I need a fresh review to proceed
