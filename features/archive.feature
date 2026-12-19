Feature: Recover a reviewed project without altering the original
  Scenario: Local work survives a round trip
    Given an independent repository with staged, unstaged, untracked and ignored work
    When I archive it and restore the verified receipt to a fresh directory
    Then the retained bytes and Git state match
    And the original is unchanged

  Scenario: Explicit artifact exception
    Given a reviewed generated file and a personal file beside it
    When I choose to omit only the generated file
    Then the restored project includes the personal file

  Scenario Outline: Failed preservation
    Given a reviewed project
    When <failure> interrupts preservation
    Then no unverified output is offered as a successful restore
    And the original is unchanged
    Examples:
      | failure |
      | cancellation |
      | an out-of-space write |
      | a changed source |
      | a conflicting path |
      | a corrupt archive |

  Scenario: Interrupted archive beside a completed one
    Given one verified archive and an unfinished staging directory
    When I open Archive history
    Then I see the unfinished location separately
    And I can still restore the verified copy

  @pa_7_4
  Scenario: Retry only the failed archive
    Given the first archive succeeded
    And I skipped the second project
    And the third archive failed because the drive filled up
    When I review the queue result
    Then I see each project with its outcome and the reason for the failure
    And I can review just the failed project again with a fresh confirmation
    And the verified archive and skipped project stay untouched

  @pa_7_4
  Scenario: Find a verified copy after restarting
    Given I archived two projects with the same name from different roots
    When I look up that name in Archive history after restarting
    Then I can distinguish the originals by path and archive date
    And I can open the correct archive location without starting a restore

  @pa_7_4
  Scenario: Leave a retry without approving it
    Given I reopened a failed project from the queue summary
    When I press Escape during the new review
    Then the failed item remains available in the summary
    And no new ZIP has been created
    And reviewing it again requires a fresh decision

  Scenario: Secrets stay out of the archive
    Given a project has an environment file and a private key
    When I archive the project
    Then the review says those files are left out
    And the archive does not contain them
    And they stay in the project folder
