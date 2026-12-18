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
